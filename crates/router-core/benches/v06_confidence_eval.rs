use serde::{Deserialize, Serialize};
use skill_ranking::{
    EmbeddingProvider, HybridRetrievalBackend, ModelManager, RetrievalBackend, RetrievalMode,
};
use skill_registry::{LocalRegistry, SkillMetadata};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const EXPECTED_DATASET_SHA256: &str =
    "57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3";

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
    #[allow(dead_code)]
    domain: String,
    #[allow(dead_code)]
    formulation: String,
    query: String,
    relevant: HashMap<String, u32>,
}

#[derive(Debug, Serialize)]
struct NegativeQueryOutcome {
    id: String,
    top1_confidence: f64,
    confidence_band: String,
    abstained: bool,
}

#[derive(Debug, Serialize)]
struct V06ModeSummary {
    mode: String,
    inference_backend: String,
    query_count: usize,
    positive_query_count: usize,
    negative_query_count: usize,
    mrr_at_10: f64,
    recall_at_10: f64,
    precision_at_10: f64,
    ndcg_at_10: f64,
    negative_abstention_rate: f64,
    negative_false_positive_rate: f64,
    positive_false_abstention_rate: f64,
    pos_top1_confidence_min: f64,
    pos_top1_confidence_p10: f64,
    pos_top1_confidence_median: f64,
    pos_top1_confidence_max: f64,
    neg_top1_confidence_min: f64,
    neg_top1_confidence_max: f64,
    negative_queries: Vec<NegativeQueryOutcome>,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
}

#[derive(Debug, Serialize)]
struct V06SplitReport {
    split: String,
    modes: Vec<V06ModeSummary>,
}

#[derive(Debug, Serialize)]
struct V06EvalReport {
    schema_version: String,
    dataset_path: String,
    dataset_sha256: String,
    dataset_schema_version: String,
    dataset_type: String,
    review_status: String,
    corpus_size: usize,
    onnx_evaluated: bool,
    model_id: Option<String>,
    model_revision: Option<String>,
    embedding_compute_ms: Option<f64>,
    peak_rss_mb: Option<f64>,
    splits: Vec<V06SplitReport>,
}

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

fn read_peak_rss_mb() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let status = fs::read_to_string("/proc/self/status").ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmHWM:") {
                let kb_str = rest.split_whitespace().next()?;
                let kb: f64 = kb_str.parse().ok()?;
                return Some((kb / 1024.0 * 100.0).round() / 100.0);
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn eval_metrics(ranked_ids: &[String], relevant: &HashMap<String, u32>) -> (f64, f64, f64, f64) {
    let pos_rel_count = relevant.values().filter(|&&r| r > 0).count();
    if pos_rel_count == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut mrr = 0.0;
    let mut hits = 0usize;
    let mut dcg = 0.0;
    let top_k = ranked_ids.iter().take(10).collect::<Vec<_>>();
    for (idx, id) in top_k.iter().enumerate() {
        if let Some(&rel) = relevant.get(id.as_str()) {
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
    let recall = hits as f64 / pos_rel_count as f64;
    let precision = hits as f64 / 10.0;
    let mut ideal_rels: Vec<u32> = relevant.values().copied().filter(|&r| r > 0).collect();
    ideal_rels.sort_unstable_by(|a, b| b.cmp(a));
    let mut idcg = 0.0;
    for (idx, &rel) in ideal_rels.iter().take(10).enumerate() {
        let gain = (1u32 << rel) as f64 - 1.0;
        idcg += gain / ((idx as f64 + 2.0).log2());
    }
    let ndcg = if idcg > 0.0 { dcg / idcg } else { 0.0 };
    (mrr, recall, precision, ndcg)
}

#[cfg(feature = "onnx")]
struct OnnxBundle {
    provider: skill_ranking::OnnxEmbeddingProvider,
    revision: String,
    embedding_compute_ms: f64,
    cached: HashMap<String, Vec<f32>>,
}

#[cfg(feature = "onnx")]
fn load_onnx_embeddings(
    root: &std::path::Path,
    skills: &[SkillMetadata],
) -> Result<OnnxBundle, String> {
    use skill_discovery::SqliteCatalogueStore;
    use skill_ranking::{OnnxEmbeddingProvider, DEFAULT_INDEX_BATCH_SIZE};
    use skill_registry::{CatalogueStore, StoredEmbedding};
    use std::collections::HashSet;

    let model_dir = std::env::var("SKILL_ROUTER_MODEL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| ModelManager::default_model_dir(root));
    let manifest = ModelManager::verify_model(&model_dir)
        .map_err(|e| format!("ModelManager::verify_model({}): {}", model_dir.display(), e))?;
    let provider = OnnxEmbeddingProvider::load(&model_dir)
        .map_err(|e| format!("OnnxEmbeddingProvider::load: {}", e))?;

    let db_path = std::env::temp_dir().join("skill_router_v06_eval.db");
    let _ = fs::remove_file(&db_path);
    let mut store = SqliteCatalogueStore::open(&db_path)
        .map_err(|e| format!("SqliteCatalogueStore::open: {}", e))?;
    store
        .upsert_batch(skills)
        .map_err(|e| format!("upsert_batch: {}", e))?;

    let ids: Vec<String> = skills.iter().map(|s| s.id.clone()).collect();
    let existing = store
        .get_embeddings_for_ids(&ids, provider.model_id())
        .map_err(|e| format!("get_embeddings_for_ids: {}", e))?;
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
            .map_err(|e| format!("embed_batch: {}", e))?;
        let mut records = Vec::with_capacity(vecs.len());
        for ((skill, text), vec) in chunk.iter().zip(&texts).zip(vecs) {
            records.push(StoredEmbedding {
                skill_id: skill.id.clone(),
                model_id: provider.model_id().to_string(),
                dims,
                vector: vec,
                content_sha256: skill_registry::compute_sha256(text),
            });
        }
        store
            .upsert_embeddings_batch(&records)
            .map_err(|e| format!("upsert_embeddings_batch: {}", e))?;
    }
    let embedding_compute_ms = t_comp.elapsed().as_secs_f64() * 1000.0;
    let stored = store
        .get_embeddings_for_ids(&ids, provider.model_id())
        .map_err(|e| format!("get_embeddings_for_ids: {}", e))?;
    let cached: HashMap<String, Vec<f32>> =
        stored.into_iter().map(|e| (e.skill_id, e.vector)).collect();
    let _ = fs::remove_file(&db_path);

    Ok(OnnxBundle {
        provider,
        revision: manifest.revision,
        embedding_compute_ms,
        cached,
    })
}

fn evaluate_split(
    split_name: &str,
    queries: &[&QueryEntry],
    candidates: &[SkillMetadata],
    cached_embeddings: &HashMap<String, Vec<f32>>,
    neural_provider: Option<&dyn EmbeddingProvider>,
) -> Result<V06SplitReport, String> {
    let mut modes: Vec<(&str, &str, RetrievalMode, bool)> = Vec::new();
    if neural_provider.is_some() {
        modes.push((
            "neural_only",
            "onnx_real",
            RetrievalMode::HybridLexicalAndNeural { neural_weight: 1.0 },
            true,
        ));
        modes.push((
            "hybrid_calibrated_w035",
            "onnx_real",
            RetrievalMode::HybridCalibrated {
                neural_weight: 0.35,
            },
            true,
        ));
        modes.push((
            "hybrid_calibrated_w065",
            "onnx_real",
            RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            true,
        ));
    }
    modes.push((
        "bm25_fallback",
        "bm25_fallback",
        RetrievalMode::LexicalOnly,
        false,
    ));
    modes.push((
        "3gram_fallback",
        "ngram_fallback",
        RetrievalMode::HybridLexicalAndNgram,
        false,
    ));

    let empty_cache: HashMap<String, Vec<f32>> = HashMap::new();
    let mut out_modes = Vec::with_capacity(modes.len());

    for (label, backend_kind, mode, uses_neural) in modes {
        let backend = HybridRetrievalBackend {
            mode,
            neural_provider: if uses_neural { neural_provider } else { None },
        };
        let cache = if uses_neural {
            cached_embeddings
        } else {
            &empty_cache
        };
        if let Some(first_q) = queries.first() {
            let _ = backend.search(&first_q.query, candidates, cache, "antigravity", 10);
        }

        let mut lats = Vec::with_capacity(queries.len());
        let mut mrrs = Vec::new();
        let mut recs = Vec::new();
        let mut precs = Vec::new();
        let mut ndcgs = Vec::new();
        let mut pos_confs = Vec::new();
        let mut neg_confs = Vec::new();
        let mut neg_outcomes = Vec::new();
        let mut pos_abstained = 0usize;
        let mut neg_abstained = 0usize;
        let mut pos_count = 0usize;
        let mut neg_count = 0usize;

        for q in queries {
            let t0 = Instant::now();
            let resp = backend
                .search(&q.query, candidates, cache, "antigravity", 10)
                .map_err(|e| format!("search failed on {}: {}", q.id, e))?;
            if uses_neural && resp.fallback_used {
                return Err(format!(
                    "Unexpected fallback in ONNX mode {} on {}: {:?}",
                    label, q.id, resp.fallback_reason
                ));
            }
            lats.push(t0.elapsed().as_secs_f64() * 1000.0);

            let is_neg = !q.relevant.values().any(|&r| r > 0);
            if is_neg {
                neg_count += 1;
                neg_confs.push(f64::from(resp.top_confidence));
                if resp.abstained {
                    neg_abstained += 1;
                }
                neg_outcomes.push(NegativeQueryOutcome {
                    id: q.id.clone(),
                    top1_confidence: f64::from(resp.top_confidence),
                    confidence_band: resp.confidence_band.as_str().to_string(),
                    abstained: resp.abstained,
                });
            } else {
                pos_count += 1;
                pos_confs.push(f64::from(resp.top_confidence));
                if resp.abstained {
                    pos_abstained += 1;
                }
                let ids: Vec<String> = resp.ranked.iter().map(|r| r.skill.id.clone()).collect();
                let (m, r, p, n) = eval_metrics(&ids, &q.relevant);
                mrrs.push(m);
                recs.push(r);
                precs.push(p);
                ndcgs.push(n);
            }
        }

        lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        pos_confs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        neg_confs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let mean = |v: &[f64]| -> f64 {
            if v.is_empty() {
                0.0
            } else {
                v.iter().sum::<f64>() / v.len() as f64
            }
        };
        let neg_abs_rate = if neg_count > 0 {
            neg_abstained as f64 / neg_count as f64
        } else {
            0.0
        };
        let pos_fa_rate = if pos_count > 0 {
            pos_abstained as f64 / pos_count as f64
        } else {
            0.0
        };

        out_modes.push(V06ModeSummary {
            mode: label.to_string(),
            inference_backend: backend_kind.to_string(),
            query_count: queries.len(),
            positive_query_count: pos_count,
            negative_query_count: neg_count,
            mrr_at_10: mean(&mrrs),
            recall_at_10: mean(&recs),
            precision_at_10: mean(&precs),
            ndcg_at_10: mean(&ndcgs),
            negative_abstention_rate: neg_abs_rate,
            negative_false_positive_rate: 1.0 - neg_abs_rate,
            positive_false_abstention_rate: pos_fa_rate,
            pos_top1_confidence_min: *pos_confs.first().unwrap_or(&0.0),
            pos_top1_confidence_p10: percentile(&pos_confs, 0.10),
            pos_top1_confidence_median: percentile(&pos_confs, 0.50),
            pos_top1_confidence_max: *pos_confs.last().unwrap_or(&0.0),
            neg_top1_confidence_min: *neg_confs.first().unwrap_or(&0.0),
            neg_top1_confidence_max: *neg_confs.last().unwrap_or(&0.0),
            negative_queries: neg_outcomes,
            p50_ms: percentile(&lats, 0.50),
            p95_ms: percentile(&lats, 0.95),
            p99_ms: percentile(&lats, 0.99),
        });
    }

    Ok(V06SplitReport {
        split: split_name.to_string(),
        modes: out_modes,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let enforce_onnx = args.iter().any(|a| a == "--enforce-onnx");
    let json_out = args
        .windows(2)
        .find(|w| w[0] == "--json-out")
        .map(|w| PathBuf::from(&w[1]));

    let root = repo_root();
    let ds_path = root.join("benchmarks/v0.5/real_queries_v3.json");
    let actual_sha = match ModelManager::sha256_file(&ds_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to hash dataset {}: {}", ds_path.display(), e);
            return ExitCode::from(1);
        }
    };
    if actual_sha != EXPECTED_DATASET_SHA256 {
        eprintln!(
            "Dataset SHA-256 mismatch: expected {}, actual {}",
            EXPECTED_DATASET_SHA256, actual_sha
        );
        return ExitCode::from(1);
    }

    let ds_raw = match fs::read_to_string(&ds_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read dataset {}: {}", ds_path.display(), e);
            return ExitCode::from(1);
        }
    };
    let ds: QueryDataset = match serde_json::from_str(&ds_raw) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to parse dataset: {}", e);
            return ExitCode::from(1);
        }
    };
    let mut skills = LocalRegistry::new(&root).get_all_skills();
    skills.sort_by(|a, b| a.id.cmp(&b.id));

    #[cfg(feature = "onnx")]
    let onnx_bundle = match load_onnx_embeddings(&root, &skills) {
        Ok(b) => Some(b),
        Err(e) => {
            if enforce_onnx {
                eprintln!("ERROR (--enforce-onnx): {}", e);
                return ExitCode::from(1);
            }
            eprintln!("ONNX unavailable (running fallback modes only): {}", e);
            None
        }
    };
    #[cfg(not(feature = "onnx"))]
    let onnx_bundle: Option<()> = {
        if enforce_onnx {
            eprintln!("ERROR (--enforce-onnx): binary compiled without 'onnx' feature");
            return ExitCode::from(1);
        }
        None
    };

    let tune_q: Vec<&QueryEntry> = ds.queries.iter().filter(|q| q.split == "tune").collect();
    let eval_q: Vec<&QueryEntry> = ds.queries.iter().filter(|q| q.split == "eval").collect();

    #[cfg(feature = "onnx")]
    let (onnx_evaluated, model_id, model_revision, embedding_compute_ms, cached_ref, prov_ref) =
        match &onnx_bundle {
            Some(b) => (
                true,
                Some(b.provider.model_id().to_string()),
                Some(b.revision.clone()),
                Some(b.embedding_compute_ms),
                &b.cached,
                Some(&b.provider as &dyn EmbeddingProvider),
            ),
            None => {
                static EMPTY: std::sync::OnceLock<HashMap<String, Vec<f32>>> =
                    std::sync::OnceLock::new();
                (
                    false,
                    None,
                    None,
                    None,
                    EMPTY.get_or_init(HashMap::new),
                    None,
                )
            }
        };
    #[cfg(not(feature = "onnx"))]
    let (onnx_evaluated, model_id, model_revision, embedding_compute_ms, cached_ref, prov_ref) = {
        let _ = onnx_bundle;
        static EMPTY: std::sync::OnceLock<HashMap<String, Vec<f32>>> = std::sync::OnceLock::new();
        (
            false,
            None::<String>,
            None::<String>,
            None::<f64>,
            EMPTY.get_or_init(HashMap::new),
            None::<&dyn EmbeddingProvider>,
        )
    };

    let tune_rep = match evaluate_split("tune", &tune_q, &skills, cached_ref, prov_ref) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tune eval failed: {}", e);
            return ExitCode::from(1);
        }
    };
    let eval_rep = match evaluate_split("eval", &eval_q, &skills, cached_ref, prov_ref) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("eval eval failed: {}", e);
            return ExitCode::from(1);
        }
    };

    let report = V06EvalReport {
        schema_version: "1.1".to_string(),
        dataset_path: "benchmarks/v0.5/real_queries_v3.json".to_string(),
        dataset_sha256: actual_sha,
        dataset_schema_version: ds.schema_version,
        dataset_type: ds.dataset_type,
        review_status: ds.review_status,
        corpus_size: skills.len(),
        onnx_evaluated,
        model_id,
        model_revision,
        embedding_compute_ms,
        peak_rss_mb: read_peak_rss_mb(),
        splits: vec![tune_rep, eval_rep],
    };

    let json = serde_json::to_string_pretty(&report).unwrap();
    if let Some(out_path) = json_out {
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(&out_path, &json) {
            eprintln!("Failed to write {}: {}", out_path.display(), e);
            return ExitCode::from(1);
        }
    }
    println!("{}", json);
    ExitCode::SUCCESS
}
