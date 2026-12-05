use std::process::ExitCode;

#[cfg(feature = "onnx")]
mod eval_impl {
    use serde::{Deserialize, Serialize};
    use skill_discovery::SqliteCatalogueStore;
    use skill_ranking::{
        EmbeddingProvider, HybridRetrievalBackend, ModelManager, OnnxEmbeddingProvider,
        RetrievalBackend, RetrievalMode, DEFAULT_INDEX_BATCH_SIZE,
    };
    use skill_registry::{CatalogueStore, LocalRegistry, SkillMetadata, StoredEmbedding};
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Instant;

    #[derive(Debug, Deserialize)]
    struct QueryDataset {
        schema_version: String,
        dataset_type: String,
        review_status: String,
        queries: Vec<QueryEntry>,
    }

    #[derive(Debug, Deserialize)]
    struct QueryEntry {
        id: String,
        split: String,
        domain: String,
        formulation: String,
        query: String,
        relevant: HashMap<String, u32>,
    }

    #[derive(Debug, Serialize)]
    struct MetricWithUncertainty {
        mean: f64,
        std_err: f64,
        ci95_half_width: f64,
    }

    #[derive(Debug, Serialize)]
    struct ModeMetrics {
        mode: String,
        query_count: usize,
        positive_query_count: usize,
        negative_query_count: usize,
        mrr_at_10: MetricWithUncertainty,
        recall_at_10: MetricWithUncertainty,
        ndcg_at_10: MetricWithUncertainty,
        zero_hit_count: usize,
        exact_top1_count: usize,
        p50_ms: f64,
        p95_ms: f64,
        p99_ms: f64,
    }

    #[derive(Debug, Serialize)]
    struct PerQueryResult {
        id: String,
        split: String,
        domain: String,
        formulation: String,
        query: String,
        mode: String,
        is_negative: bool,
        mrr_at_10: f64,
        recall_at_10: f64,
        ndcg_at_10: f64,
        failure_category: String,
        top3_ids: Vec<String>,
        top1_score: f64,
        expected_ids: Vec<String>,
    }

    #[derive(Debug, Serialize)]
    struct SplitReport {
        split: String,
        query_count: usize,
        positive_query_count: usize,
        negative_query_count: usize,
        modes: Vec<ModeMetrics>,
        per_query: Vec<PerQueryResult>,
    }

    #[derive(Debug, Serialize)]
    struct M3RetrievalEvalReport {
        schema_version: String,
        milestone: String,
        dataset_path: String,
        dataset_schema_version: String,
        dataset_type: String,
        review_status: String,
        dataset_sha256: String,
        corpus_size: usize,
        model_id: String,
        model_revision: String,
        embedding_compute_ms: f64,
        sqlite_cache_read_ms: f64,
        splits: Vec<SplitReport>,
    }

    type EmbeddingCacheResult = (f64, f64, HashMap<String, Vec<f32>>);

    fn repo_root() -> PathBuf {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or(manifest_dir)
    }

    fn percentile(sorted: &[f64], p: f64) -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
        sorted[idx.min(sorted.len() - 1)]
    }

    fn summarize_metric(values: &[f64]) -> MetricWithUncertainty {
        if values.is_empty() {
            return MetricWithUncertainty {
                mean: 0.0,
                std_err: 0.0,
                ci95_half_width: 0.0,
            };
        }
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let variance = if values.len() > 1 {
            values
                .iter()
                .map(|v| {
                    let d = v - mean;
                    d * d
                })
                .sum::<f64>()
                / (n - 1.0)
        } else {
            0.0
        };
        let std_err = (variance / n).sqrt();
        MetricWithUncertainty {
            mean,
            std_err,
            ci95_half_width: 1.96 * std_err,
        }
    }

    fn eval_metrics(ranked_ids: &[String], relevant: &HashMap<String, u32>) -> (f64, f64, f64) {
        if relevant.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut mrr = 0.0;
        let mut hits = 0usize;
        let mut dcg = 0.0;
        for (idx, id) in ranked_ids.iter().take(10).enumerate() {
            if let Some(&rel) = relevant.get(id) {
                if rel > 0 {
                    if mrr == 0.0 {
                        mrr = 1.0 / (idx as f64 + 1.0);
                    }
                    hits += 1;
                    let gain = (1u32 << rel) as f64 - 1.0;
                    dcg += gain / ((idx as f64 + 2.0).log2());
                }
            }
        }
        let pos_rel_count = relevant.values().filter(|&&r| r > 0).count();
        if pos_rel_count == 0 {
            return (0.0, 0.0, 0.0);
        }
        let recall = hits as f64 / pos_rel_count as f64;
        let mut ideal_rels: Vec<u32> = relevant.values().copied().filter(|&r| r > 0).collect();
        ideal_rels.sort_unstable_by(|a, b| b.cmp(a));
        let mut idcg = 0.0;
        for (idx, &rel) in ideal_rels.iter().take(10).enumerate() {
            let gain = (1u32 << rel) as f64 - 1.0;
            idcg += gain / ((idx as f64 + 2.0).log2());
        }
        let ndcg = if idcg > 0.0 { dcg / idcg } else { 0.0 };
        (mrr, recall, ndcg)
    }

    fn compute_and_cache_embeddings(
        store: &mut SqliteCatalogueStore,
        provider: &OnnxEmbeddingProvider,
        skills: &[SkillMetadata],
        model_id: &str,
    ) -> Result<EmbeddingCacheResult, String> {
        let ids: Vec<String> = skills.iter().map(|s| s.id.clone()).collect();
        let existing = store
            .get_embeddings_for_ids(&ids, model_id)
            .map_err(|e| format!("get_embeddings_for_ids failed: {}", e))?;
        let existing_ids: HashSet<String> = existing.into_iter().map(|e| e.skill_id).collect();
        let missing: Vec<&SkillMetadata> = skills
            .iter()
            .filter(|s| !existing_ids.contains(&s.id))
            .collect();

        let t_comp = Instant::now();
        let dims = provider.dimensions();
        for chunk in missing.chunks(DEFAULT_INDEX_BATCH_SIZE) {
            let texts: Vec<String> = chunk
                .iter()
                .map(|s| format!("{} {}", s.name, s.description))
                .collect();
            let text_refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
            let vecs = provider
                .embed_batch(&text_refs)
                .map_err(|e| format!("embed_batch failed: {}", e))?;
            let mut chunk_records = Vec::with_capacity(vecs.len());
            for (skill, vec) in chunk.iter().zip(vecs) {
                chunk_records.push(StoredEmbedding {
                    skill_id: skill.id.clone(),
                    model_id: model_id.to_string(),
                    dims,
                    vector: vec,
                    content_sha256: String::new(),
                });
            }
            store
                .upsert_embeddings_batch(&chunk_records)
                .map_err(|e| format!("upsert_embeddings_batch failed: {}", e))?;
        }
        let embedding_compute_ms = t_comp.elapsed().as_secs_f64() * 1000.0;

        let t_read = Instant::now();
        let stored = store
            .get_embeddings_for_ids(&ids, model_id)
            .map_err(|e| format!("get_embeddings_for_ids failed: {}", e))?;
        let cached: HashMap<String, Vec<f32>> =
            stored.into_iter().map(|e| (e.skill_id, e.vector)).collect();
        let sqlite_cache_read_ms = t_read.elapsed().as_secs_f64() * 1000.0;

        Ok((embedding_compute_ms, sqlite_cache_read_ms, cached))
    }

    fn evaluate_split(
        split_name: &str,
        queries: &[&QueryEntry],
        candidates: &[SkillMetadata],
        cached_embeddings: &HashMap<String, Vec<f32>>,
        provider: &OnnxEmbeddingProvider,
    ) -> Result<SplitReport, String> {
        let modes: Vec<(&str, RetrievalMode)> = vec![
            ("bm25", RetrievalMode::LexicalOnly),
            ("3gram", RetrievalMode::HybridLexicalAndNgram),
            (
                "neural_only",
                RetrievalMode::HybridLexicalAndNeural { neural_weight: 1.0 },
            ),
            (
                "legacy_hybrid_w035",
                RetrievalMode::HybridLexicalAndNeural {
                    neural_weight: 0.35,
                },
            ),
            (
                "legacy_hybrid_w050",
                RetrievalMode::HybridLexicalAndNeural {
                    neural_weight: 0.50,
                },
            ),
            (
                "rrf_w050",
                RetrievalMode::HybridRrf {
                    neural_weight: 0.50,
                    rrf_k: 60.0,
                },
            ),
            (
                "rrf_w065",
                RetrievalMode::HybridRrf {
                    neural_weight: 0.65,
                    rrf_k: 60.0,
                },
            ),
            (
                "calibrated_w050",
                RetrievalMode::HybridCalibrated {
                    neural_weight: 0.50,
                },
            ),
            (
                "calibrated_w065",
                RetrievalMode::HybridCalibrated {
                    neural_weight: 0.65,
                },
            ),
        ];

        let pos_count = queries
            .iter()
            .filter(|q| q.relevant.values().any(|&r| r > 0))
            .count();
        let neg_count = queries.len().saturating_sub(pos_count);
        let mut mode_results = Vec::with_capacity(modes.len());
        let mut per_query = Vec::new();

        for (label, mode) in modes {
            let uses_neural = matches!(
                mode,
                RetrievalMode::HybridLexicalAndNeural { .. }
                    | RetrievalMode::HybridRrf { .. }
                    | RetrievalMode::HybridCalibrated { .. }
            );
            let backend = HybridRetrievalBackend {
                mode,
                neural_provider: if uses_neural { Some(provider) } else { None },
            };

            if let Some(first_q) = queries.first() {
                let _ = backend.search(
                    &first_q.query,
                    candidates,
                    cached_embeddings,
                    "antigravity",
                    10,
                );
            }

            let mut lats = Vec::with_capacity(queries.len());
            let mut mrr_vals = Vec::with_capacity(pos_count);
            let mut rec_vals = Vec::with_capacity(pos_count);
            let mut ndcg_vals = Vec::with_capacity(pos_count);
            let mut zero_hit_count = 0usize;
            let mut exact_top1_count = 0usize;
            let record_per_query = matches!(label, "bm25" | "neural_only" | "calibrated_w065");

            for q in queries {
                let t0 = Instant::now();
                let resp = backend
                    .search(&q.query, candidates, cached_embeddings, "antigravity", 10)
                    .map_err(|e| format!("backend.search({}) failed: {}", label, e))?;
                if uses_neural && resp.fallback_used {
                    return Err(format!(
                        "Unexpected fallback in live ONNX mode {}: {:?}",
                        label, resp.fallback_reason
                    ));
                }
                lats.push(t0.elapsed().as_secs_f64() * 1000.0);
                let top_ids: Vec<String> = resp.ranked.iter().map(|r| r.skill.id.clone()).collect();
                let top1_score = resp
                    .ranked
                    .first()
                    .map(|r| r.relevance_score)
                    .unwrap_or(0.0);

                let is_neg = !q.relevant.values().any(|&r| r > 0);
                let (m, r, n, failure_cat) = if is_neg {
                    (0.0, 0.0, 0.0, "negative_query".to_string())
                } else {
                    let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
                    mrr_vals.push(m);
                    rec_vals.push(r);
                    ndcg_vals.push(n);
                    let cat = if m == 0.0 {
                        zero_hit_count += 1;
                        "zero_hit".to_string()
                    } else if (m - 1.0).abs() < 1e-9 {
                        exact_top1_count += 1;
                        "exact_top1".to_string()
                    } else {
                        "low_rank_hit".to_string()
                    };
                    (m, r, n, cat)
                };

                if record_per_query {
                    let mut expected_ids: Vec<String> = q
                        .relevant
                        .iter()
                        .filter(|&(_, &g)| g > 0)
                        .map(|(k, _)| k.clone())
                        .collect();
                    expected_ids.sort();
                    per_query.push(PerQueryResult {
                        id: q.id.clone(),
                        split: q.split.clone(),
                        domain: q.domain.clone(),
                        formulation: q.formulation.clone(),
                        query: q.query.clone(),
                        mode: label.to_string(),
                        is_negative: is_neg,
                        mrr_at_10: m,
                        recall_at_10: r,
                        ndcg_at_10: n,
                        failure_category: failure_cat,
                        top3_ids: top_ids.into_iter().take(3).collect(),
                        top1_score: f64::from(top1_score),
                        expected_ids,
                    });
                }
            }

            lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mrr_stat = summarize_metric(&mrr_vals);
            let rec_stat = summarize_metric(&rec_vals);
            let ndcg_stat = summarize_metric(&ndcg_vals);

            println!(
                "[{}:{}] {:<18} MRR@10={:.3}±{:.3} Rec@10={:.3}±{:.3} nDCG@10={:.3}±{:.3} zero_hit={} P50={:.2}ms",
                split_name,
                queries.len(),
                label,
                mrr_stat.mean,
                mrr_stat.ci95_half_width,
                rec_stat.mean,
                rec_stat.ci95_half_width,
                ndcg_stat.mean,
                ndcg_stat.ci95_half_width,
                zero_hit_count,
                percentile(&lats, 0.50),
            );

            mode_results.push(ModeMetrics {
                mode: label.to_string(),
                query_count: queries.len(),
                positive_query_count: pos_count,
                negative_query_count: neg_count,
                mrr_at_10: mrr_stat,
                recall_at_10: rec_stat,
                ndcg_at_10: ndcg_stat,
                zero_hit_count,
                exact_top1_count,
                p50_ms: percentile(&lats, 0.50),
                p95_ms: percentile(&lats, 0.95),
                p99_ms: percentile(&lats, 0.99),
            });
        }

        Ok(SplitReport {
            split: split_name.to_string(),
            query_count: queries.len(),
            positive_query_count: pos_count,
            negative_query_count: neg_count,
            modes: mode_results,
            per_query,
        })
    }

    pub fn run(enforce_live: bool) -> ExitCode {
        let root = repo_root();
        let model_dir = std::env::var("SKILL_ROUTER_MODEL_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| ModelManager::default_model_dir(&root));

        if !model_dir.exists() {
            let msg = format!("Local ONNX model dir not found: {}", model_dir.display());
            if enforce_live {
                eprintln!("ERROR: {msg}");
                return ExitCode::from(1);
            }
            println!("SKIPPED: {msg}");
            return ExitCode::SUCCESS;
        }

        let manifest = match ModelManager::verify_model(&model_dir) {
            Ok(m) => m,
            Err(e) => {
                if enforce_live {
                    eprintln!("ERROR verifying ONNX model: {e}");
                    return ExitCode::from(1);
                }
                println!("SKIPPED: {e}");
                return ExitCode::SUCCESS;
            }
        };
        let provider = match OnnxEmbeddingProvider::load(&model_dir) {
            Ok(p) => p,
            Err(e) => {
                if enforce_live {
                    eprintln!("ERROR loading ONNX provider: {e}");
                    return ExitCode::from(1);
                }
                println!("SKIPPED: {e}");
                return ExitCode::SUCCESS;
            }
        };

        let dataset_rel = "benchmarks/v0.5/real_queries_v3.json";
        let dataset_path = root.join(dataset_rel);
        let dataset_sha256 = ModelManager::sha256_file(&dataset_path).expect("dataset sha256");
        let dataset_raw = fs::read_to_string(&dataset_path).expect("read real_queries_v3.json");
        let dataset: QueryDataset =
            serde_json::from_str(&dataset_raw).expect("parse real_queries_v3.json");

        let skills = LocalRegistry::new(&root).get_all_skills();
        let skill_id_set: HashSet<String> = skills.iter().map(|s| s.id.clone()).collect();
        for q in &dataset.queries {
            for rel_id in q.relevant.keys() {
                assert!(
                    skill_id_set.contains(rel_id),
                    "Query {} references missing skill ID '{}'",
                    q.id,
                    rel_id
                );
            }
        }

        let db_path = std::env::temp_dir().join("skill_router_v05_m3_eval.db");
        let _ = fs::remove_file(&db_path);
        let mut store = SqliteCatalogueStore::open(&db_path).expect("open sqlite store");
        store.upsert_batch(&skills).expect("upsert skills");

        let (embedding_compute_ms, sqlite_cache_read_ms, cached_embeddings) =
            compute_and_cache_embeddings(&mut store, &provider, &skills, provider.model_id())
                .expect("compute/cache embeddings");

        let tune_qs: Vec<&QueryEntry> = dataset
            .queries
            .iter()
            .filter(|q| q.split == "tune")
            .collect();
        let eval_qs: Vec<&QueryEntry> = dataset
            .queries
            .iter()
            .filter(|q| q.split == "eval")
            .collect();

        let tune_report = evaluate_split("tune", &tune_qs, &skills, &cached_embeddings, &provider)
            .expect("evaluate tune split");
        let eval_report = evaluate_split("eval", &eval_qs, &skills, &cached_embeddings, &provider)
            .expect("evaluate eval split");

        let report = M3RetrievalEvalReport {
            schema_version: "1.0".to_string(),
            milestone: "V0.5-M3-RETRIEVAL-EVAL".to_string(),
            dataset_path: dataset_rel.to_string(),
            dataset_schema_version: dataset.schema_version,
            dataset_type: dataset.dataset_type,
            review_status: dataset.review_status,
            dataset_sha256,
            corpus_size: skills.len(),
            model_id: provider.model_id().to_string(),
            model_revision: manifest.revision,
            embedding_compute_ms,
            sqlite_cache_read_ms,
            splits: vec![tune_report, eval_report],
        };

        let out_dir = root.join("docs/release/v0.5/evidence");
        fs::create_dir_all(&out_dir).expect("create evidence dir");
        let json_path = out_dir.join("m3-retrieval-eval.json");
        fs::write(
            &json_path,
            serde_json::to_string_pretty(&report).expect("serialize report"),
        )
        .expect("write m3-retrieval-eval.json");
        println!("Wrote {}", json_path.display());

        let _ = fs::remove_file(&db_path);
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let enforce_live = std::env::args().any(|a| a == "--enforce-live");
    #[cfg(feature = "onnx")]
    {
        eval_impl::run(enforce_live)
    }
    #[cfg(not(feature = "onnx"))]
    {
        if enforce_live {
            eprintln!("ERROR: --enforce-live requires --features onnx");
            return ExitCode::from(1);
        }
        println!("SKIPPED: built without --features onnx");
        ExitCode::SUCCESS
    }
}
