use std::process::ExitCode;

#[cfg(feature = "onnx")]
mod live_impl {
    use serde::{Deserialize, Serialize};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::process::ExitCode;

    #[derive(Debug, Deserialize)]
    struct QueryDataset {
        #[allow(dead_code)]
        schema_version: String,
        dataset_type: String,
        seed: Option<u64>,
        queries: Vec<QueryEntry>,
    }

    #[derive(Debug, Deserialize)]
    struct QueryEntry {
        #[allow(dead_code)]
        id: String,
        #[serde(default)]
        split: Option<String>,
        #[allow(dead_code)]
        domain: String,
        query: String,
        relevant: HashMap<String, u32>,
    }

    #[derive(Debug, Serialize)]
    struct ModeMetrics {
        mode: String,
        query_count: usize,
        positive_query_count: usize,
        negative_query_count: usize,
        mrr_at_10: f64,
        recall_at_10: f64,
        ndcg_at_10: f64,
        p50_ms: f64,
        p95_ms: f64,
        p99_ms: f64,
    }

    #[derive(Debug, Serialize)]
    struct DatasetEvalReport {
        dataset_name: String,
        dataset_type: String,
        corpus_size: usize,
        index_construction_ms: f64,
        embedding_compute_ms: f64,
        sqlite_cache_read_ms: f64,
        modes: Vec<ModeMetrics>,
    }

    #[derive(Debug, Serialize)]
    struct LiveVerificationReport {
        schema_version: String,
        status: String,
        os: String,
        arch: String,
        model_id: String,
        model_revision: String,
        model_license: String,
        model_file: String,
        vocab_file: String,
        model_bytes: u64,
        vocab_bytes: u64,
        model_sha256: String,
        vocab_sha256: String,
        embedding_dimensions: usize,
        tokenizer_type: String,
        max_seq_len: usize,
        pooling: String,
        normalize_l2: bool,
        execution_provider: String,
        ort_version: String,
        real_dataset_version: String,
        real_dataset_sha256: String,
        cpu_threads: usize,
        model_verify_and_init_ms: f64,
        cold_inference_ms: f64,
        warm_inference_p50_ms: f64,
        batch_throughput_texts_per_sec: f64,
        rss_before_model_mb: f64,
        rss_after_model_load_mb: f64,
        rss_after_inference_mb: f64,
        peak_rss_mb: f64,
        datasets: Vec<DatasetEvalReport>,
    }

    fn repo_root() -> PathBuf {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or(manifest_dir)
    }

    use skill_discovery::SqliteCatalogueStore;
    use skill_ranking::{
        EmbeddingProvider, HybridRetrievalBackend, ModelManager, OnnxEmbeddingProvider,
        RetrievalBackend, RetrievalMode, MAX_BATCH_SIZE,
    };
    use skill_registry::{CatalogueStore, LocalRegistry, SkillMetadata, StoredEmbedding};
    use std::fs;
    #[allow(unused_imports)]
    use std::process::Command;
    use std::time::Instant;

    struct XorShift64(u64);
    impl XorShift64 {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    fn domain_specs() -> Vec<(&'static str, &'static str, &'static str)> {
        vec![
            (
                "rust",
                "systems programming memory safety cargo async tokio lifetimes ownership concurrency",
                "rust async tokio systems",
            ),
            (
                "postgres",
                "postgresql relational sql query optimization indexing btree vacuum execution plan",
                "postgres sql database",
            ),
            (
                "react",
                "frontend ui component state hooks typescript virtual dom jsx memoization rendering",
                "react typescript frontend",
            ),
            (
                "docker",
                "container image dockerfile multi-stage compose runtime oci layer caching",
                "docker container devops",
            ),
            (
                "kubernetes",
                "cluster orchestration pod deployment helm ingress autoscaling service mesh",
                "kubernetes k8s cloud",
            ),
            (
                "security",
                "vulnerability static analysis secret leak oauth2 jwt prompt injection guard",
                "security appsec audit",
            ),
            (
                "graphql",
                "schema query mutation resolver apollo federation subgraph typed api",
                "graphql api schema",
            ),
            (
                "python",
                "fastapi pydantic asyncio pytest virtual environment typed web api",
                "python backend api",
            ),
            (
                "terraform",
                "infrastructure as code aws state module provisioning cloud declarative",
                "terraform iac cloud",
            ),
            (
                "testing",
                "unit integration e2e mocking coverage assertions test suite regression",
                "testing qa automation",
            ),
        ]
    }

    fn build_synthetic_corpus(total_size: usize, seed: u64) -> Vec<SkillMetadata> {
        let mut rng = XorShift64(seed);
        let mut skills = Vec::with_capacity(total_size);

        for (domain, desc, tags_str) in domain_specs() {
            let tags: Vec<String> = tags_str.split_whitespace().map(String::from).collect();
            for rank in 1..=3 {
                let id = format!("gold-{}-{}", domain, rank);
                skills.push(SkillMetadata {
                    id: id.clone(),
                    name: format!("{} Master Skill {}", domain, rank),
                    slug: id,
                    description: format!("Authoritative {} guide covering {}.", domain, desc),
                    path: Some(format!(
                        "skills/synthetic/{}/gold-{}/SKILL.md",
                        domain, rank
                    )),
                    repository: Some(format!("acme/{}-skills", domain)),
                    skill_directory: Some(format!("skills/{}", domain)),
                    license: "Apache-2.0".to_string(),
                    security_status: "approved".to_string(),
                    verified: true,
                    supported_agents: Some(vec![
                        "antigravity".to_string(),
                        "claude-code".to_string(),
                    ]),
                    tags: tags.clone(),
                    stars: 500 + (rank as u64 * 100),
                    registry: "synthetic-v04".to_string(),
                    source: Some("synthetic".to_string()),
                });
            }
            for rank in 1..=2 {
                let id = format!("silver-{}-{}", domain, rank);
                skills.push(SkillMetadata {
                    id: id.clone(),
                    name: format!("{} Helper {}", domain, rank),
                    slug: id,
                    description: format!("Supporting {} workflow utilities and patterns.", domain),
                    path: Some(format!(
                        "skills/synthetic/{}/silver-{}/SKILL.md",
                        domain, rank
                    )),
                    repository: Some(format!("acme/{}-helpers", domain)),
                    skill_directory: None,
                    license: "MIT".to_string(),
                    security_status: "approved".to_string(),
                    verified: false,
                    supported_agents: Some(vec!["antigravity".to_string()]),
                    tags: vec![domain.to_string()],
                    stars: 100 + (rank as u64 * 25),
                    registry: "synthetic-v04".to_string(),
                    source: Some("synthetic".to_string()),
                });
            }
        }

        let remaining = total_size.saturating_sub(skills.len());
        let noise_words = [
            "logging",
            "metrics",
            "yaml",
            "json",
            "webhook",
            "scheduler",
            "formatter",
            "linter",
            "cli",
            "adapter",
            "middleware",
            "proxy",
            "cache",
            "queue",
            "storage",
            "config",
        ];
        for i in 0..remaining {
            let w1 = noise_words[(rng.next() as usize) % noise_words.len()];
            let w2 = noise_words[(rng.next() as usize) % noise_words.len()];
            let id = format!("distractor-{:06}", i);
            skills.push(SkillMetadata {
                id: id.clone(),
                name: format!("Generic {} {} Tool {:06}", w1, w2, i),
                slug: id,
                description: format!("General purpose {} and {} utility module #{}.", w1, w2, i),
                path: None,
                repository: Some("acme/misc-tools".to_string()),
                skill_directory: None,
                license: "Apache-2.0".to_string(),
                security_status: "approved".to_string(),
                verified: false,
                supported_agents: None,
                tags: vec![w1.to_string(), w2.to_string()],
                stars: rng.next() % 200,
                registry: "synthetic-v04".to_string(),
                source: Some("synthetic".to_string()),
            });
        }
        skills
    }

    fn percentile(sorted: &[f64], p: f64) -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        let idx = ((sorted.len() as f64) * p).ceil() as usize;
        let idx = idx.saturating_sub(1).min(sorted.len() - 1);
        sorted[idx]
    }

    fn eval_metrics(ranked_ids: &[String], relevant: &HashMap<String, u32>) -> (f64, f64, f64) {
        let k = 10usize;
        let top_k: Vec<&String> = ranked_ids.iter().take(k).collect();

        let mut mrr = 0.0;
        for (idx, id) in top_k.iter().enumerate() {
            if relevant.get(*id).copied().unwrap_or(0) > 0 {
                mrr = 1.0 / ((idx + 1) as f64);
                break;
            }
        }

        let total_rel = relevant.values().filter(|&&r| r > 0).count();
        let hits = top_k
            .iter()
            .filter(|id| relevant.get(**id).copied().unwrap_or(0) > 0)
            .count();
        let recall = if total_rel == 0 {
            0.0
        } else {
            hits as f64 / total_rel as f64
        };

        let dcg: f64 = top_k
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let rel = relevant.get(*id).copied().unwrap_or(0) as f64;
                if rel > 0.0 {
                    (2.0_f64.powf(rel) - 1.0) / ((i + 2) as f64).log2()
                } else {
                    0.0
                }
            })
            .sum();
        let mut ideal_rels: Vec<u32> = relevant.values().copied().filter(|&r| r > 0).collect();
        ideal_rels.sort_by(|a, b| b.cmp(a));
        let idcg: f64 = ideal_rels
            .iter()
            .take(k)
            .enumerate()
            .map(|(i, &rel)| (2.0_f64.powf(rel as f64) - 1.0) / ((i + 2) as f64).log2())
            .sum();
        let ndcg = if idcg == 0.0 { 0.0 } else { dcg / idcg };

        (mrr, recall, ndcg)
    }

    fn measure_peak_rss_mb() -> f64 {
        #[cfg(target_os = "linux")]
        {
            if let Ok(status) = fs::read_to_string("/proc/self/status") {
                for line in status.lines() {
                    if let Some(rest) = line.strip_prefix("VmHWM:") {
                        if let Some(kb_str) = rest.split_whitespace().next() {
                            if let Ok(kb) = kb_str.parse::<f64>() {
                                return kb / 1024.0;
                            }
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            let pid = std::process::id();
            if let Ok(out) = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!("(Get-Process -Id {}).PeakWorkingSet64", pid),
                ])
                .output()
            {
                if let Ok(s) = String::from_utf8(out.stdout) {
                    if let Ok(bytes) = s.trim().parse::<f64>() {
                        return bytes / (1024.0 * 1024.0);
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let pid = std::process::id();
            if let Ok(out) = Command::new("ps")
                .args(["-o", "rss=", "-p", &pid.to_string()])
                .output()
            {
                if let Ok(s) = String::from_utf8(out.stdout) {
                    if let Ok(kb) = s.trim().parse::<f64>() {
                        return kb / 1024.0;
                    }
                }
            }
        }
        0.0
    }

    type EmbeddingCacheResult = (f64, f64, HashMap<String, Vec<f32>>);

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
        let existing_ids: std::collections::HashSet<String> =
            existing.into_iter().map(|e| e.skill_id).collect();
        let missing: Vec<&SkillMetadata> = skills
            .iter()
            .filter(|s| !existing_ids.contains(&s.id))
            .collect();

        let t_comp = Instant::now();
        let dims = provider.dimensions();
        if !missing.is_empty() {
            let mut records: Vec<StoredEmbedding> = Vec::with_capacity(missing.len());
            for chunk in missing.chunks(MAX_BATCH_SIZE) {
                let texts: Vec<String> = chunk
                    .iter()
                    .map(|s| format!("{} {}", s.name, s.description))
                    .collect();
                let text_refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
                let vecs = provider
                    .embed_batch(&text_refs)
                    .map_err(|e| format!("embed_batch failed: {}", e))?;
                for (skill, vec) in chunk.iter().zip(vecs) {
                    records.push(StoredEmbedding {
                        skill_id: skill.id.clone(),
                        model_id: model_id.to_string(),
                        dims,
                        vector: vec,
                        content_sha256: String::new(),
                    });
                }
            }
            store
                .upsert_embeddings_batch(&records)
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

    fn evaluate_modes(
        queries: &[&QueryEntry],
        candidates: &[SkillMetadata],
        cached_embeddings: &HashMap<String, Vec<f32>>,
        provider: &OnnxEmbeddingProvider,
    ) -> Result<Vec<ModeMetrics>, String> {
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

        let mut results = Vec::with_capacity(modes.len());
        let pos_count = queries.iter().filter(|q| !q.relevant.is_empty()).count();
        let neg_count = queries.len().saturating_sub(pos_count);
        let qn = pos_count.max(1) as f64;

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

            // Warm-up run (not included in P50/P95/P99)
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
            let (mut sum_mrr, mut sum_rec, mut sum_ndcg) = (0.0, 0.0, 0.0);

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
                if !q.relevant.is_empty() {
                    let top_ids: Vec<String> =
                        resp.ranked.iter().map(|r| r.skill.id.clone()).collect();
                    let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
                    sum_mrr += m;
                    sum_rec += r;
                    sum_ndcg += n;
                }
            }
            lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

            results.push(ModeMetrics {
                mode: label.to_string(),
                query_count: queries.len(),
                positive_query_count: pos_count,
                negative_query_count: neg_count,
                mrr_at_10: sum_mrr / qn,
                recall_at_10: sum_rec / qn,
                ndcg_at_10: sum_ndcg / qn,
                p50_ms: percentile(&lats, 0.50),
                p95_ms: percentile(&lats, 0.95),
                p99_ms: percentile(&lats, 0.99),
            });
        }
        Ok(results)
    }

    pub fn run(enforce_live: bool) -> ExitCode {
        let root = repo_root();
        let model_dir = std::env::var("SKILL_ROUTER_MODEL_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                root.join(".skill-router")
                    .join("models")
                    .join("all-MiniLM-L6-v2")
            });

        if !model_dir.exists() {
            let msg = format!(
                "[SKIP] Live ONNX model directory not found at {}",
                model_dir.display()
            );
            if enforce_live {
                eprintln!("ERROR: {}", msg);
                return ExitCode::from(1);
            }
            println!("{}", msg);
            return ExitCode::SUCCESS;
        }

        let rss_before_model_mb = measure_peak_rss_mb();
        let t_init = Instant::now();
        let manifest = match ModelManager::verify_model(&model_dir) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("ERROR: Model verification failed: {}", e);
                return ExitCode::from(1);
            }
        };
        let provider = match OnnxEmbeddingProvider::load(&model_dir) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("ERROR: OnnxEmbeddingProvider::load failed: {}", e);
                return ExitCode::from(1);
            }
        };
        let model_verify_and_init_ms = t_init.elapsed().as_secs_f64() * 1000.0;
        let rss_after_model_load_mb = measure_peak_rss_mb();

        // Cold vs warm single-query inference profiling
        let t_cold = Instant::now();
        let _ = provider
            .embed_one("postgresql query optimization indexing")
            .expect("cold embed_one");
        let cold_inference_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

        let mut warm_lats = Vec::with_capacity(10);
        for _ in 0..10 {
            let tw = Instant::now();
            let _ = provider
                .embed_one("rust async tokio concurrency")
                .expect("warm embed_one");
            warm_lats.push(tw.elapsed().as_secs_f64() * 1000.0);
        }
        warm_lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let warm_inference_p50_ms = percentile(&warm_lats, 0.50);
        let rss_after_inference_mb = measure_peak_rss_mb();

        println!(
            "Loaded live ONNX model '{}' (rev {}) in {:.1} ms | cold={:.1} ms warm_p50={:.1} ms | RSS before={:.1} MB load={:.1} MB infer={:.1} MB",
            manifest.model_id,
            manifest.revision,
            model_verify_and_init_ms,
            cold_inference_ms,
            warm_inference_p50_ms,
            rss_before_model_mb,
            rss_after_model_load_mb,
            rss_after_inference_mb
        );

        let temp_dir = std::env::temp_dir().join(format!("v04_onnx_live_{}", std::process::id()));
        if let Err(e) = fs::create_dir_all(&temp_dir) {
            eprintln!("ERROR: create temp dir: {}", e);
            return ExitCode::from(1);
        }

        let mut datasets = Vec::new();

        // 1. Synthetic dataset (eval and tune splits separately)
        let synth_raw = fs::read_to_string(root.join("benchmarks/v0.4/queries.json"))
            .expect("read benchmarks/v0.4/queries.json");
        let synth_ds: QueryDataset =
            serde_json::from_str(&synth_raw).expect("parse synthetic queries.json");
        let synth_corpus = build_synthetic_corpus(100, synth_ds.seed.unwrap_or(42));
        let synth_db = temp_dir.join("synth_eval.db");
        let mut synth_store = SqliteCatalogueStore::open(&synth_db).expect("open synth db");
        let t_idx = Instant::now();
        synth_store
            .upsert_batch(&synth_corpus)
            .expect("upsert synth skills");
        let synth_idx_ms = t_idx.elapsed().as_secs_f64() * 1000.0;
        let synth_candidates = synth_corpus;
        let (synth_emb_ms, synth_read_ms, synth_cache) = compute_and_cache_embeddings(
            &mut synth_store,
            &provider,
            &synth_candidates,
            &manifest.model_id,
        )
        .expect("compute synth embeddings");

        for split_name in ["eval", "tune"] {
            let split_queries: Vec<&QueryEntry> = synth_ds
                .queries
                .iter()
                .filter(|q| q.split.as_deref() == Some(split_name))
                .collect();
            let modes = evaluate_modes(&split_queries, &synth_candidates, &synth_cache, &provider)
                .expect("evaluate synthetic split");
            for m in &modes {
                println!(
                    "[synthetic:{}] {:<12} MRR@10={:.3} Rec@10={:.3} nDCG@10={:.3} P50={:.2}ms P95={:.2}ms",
                    split_name, m.mode, m.mrr_at_10, m.recall_at_10, m.ndcg_at_10, m.p50_ms, m.p95_ms
                );
            }
            datasets.push(DatasetEvalReport {
                dataset_name: format!("synthetic_{}", split_name),
                dataset_type: synth_ds.dataset_type.clone(),
                corpus_size: synth_candidates.len(),
                index_construction_ms: synth_idx_ms,
                embedding_compute_ms: synth_emb_ms,
                sqlite_cache_read_ms: synth_read_ms,
                modes,
            });
        }

        // 2. Real repository skills dataset (tune and eval splits separately)
        let real_path = root.join("benchmarks/v0.4/real_queries.json");
        let real_raw =
            fs::read_to_string(&real_path).expect("read benchmarks/v0.4/real_queries.json");
        let real_dataset_sha256 = ModelManager::sha256_file(&real_path).unwrap_or_default();
        let real_ds: QueryDataset =
            serde_json::from_str(&real_raw).expect("parse real_queries.json");
        let local_reg = LocalRegistry::new(&root);
        let real_skills = local_reg.get_all_skills();
        let real_db = root.join(".skill-router").join("eval-cache.db");
        let mut real_store = SqliteCatalogueStore::open(&real_db).expect("open real cache db");
        let t_real_idx = Instant::now();
        real_store
            .upsert_batch(&real_skills)
            .expect("upsert real skills");
        let real_idx_ms = t_real_idx.elapsed().as_secs_f64() * 1000.0;
        let real_candidates = real_skills;
        println!(
            "Loading/computing live ONNX embeddings for {} real repository skills...",
            real_candidates.len()
        );
        let (real_emb_ms, real_read_ms, real_cache) = compute_and_cache_embeddings(
            &mut real_store,
            &provider,
            &real_candidates,
            &manifest.model_id,
        )
        .expect("compute real embeddings");
        println!(
            "Real skills embedding compute={:.1} ms; SQLite cache read={:.1} ms",
            real_emb_ms, real_read_ms
        );

        for split_name in ["tune", "eval"] {
            let split_queries: Vec<&QueryEntry> = real_ds
                .queries
                .iter()
                .filter(|q| q.split.as_deref() == Some(split_name))
                .collect();
            let real_modes =
                evaluate_modes(&split_queries, &real_candidates, &real_cache, &provider)
                    .expect("evaluate real split");
            for m in &real_modes {
                println!(
                    "[real-repo:{}:{}] {:<19} MRR@10={:.3} Rec@10={:.3} nDCG@10={:.3} P50={:.2}ms P95={:.2}ms",
                    real_candidates.len(),
                    split_name,
                    m.mode,
                    m.mrr_at_10,
                    m.recall_at_10,
                    m.ndcg_at_10,
                    m.p50_ms,
                    m.p95_ms
                );
            }
            datasets.push(DatasetEvalReport {
                dataset_name: format!("real_repository_skills_{}", split_name),
                dataset_type: real_ds.dataset_type.clone(),
                corpus_size: real_candidates.len(),
                index_construction_ms: real_idx_ms,
                embedding_compute_ms: real_emb_ms,
                sqlite_cache_read_ms: real_read_ms,
                modes: real_modes,
            });
        }

        let _ = fs::remove_dir_all(&temp_dir);

        let report = LiveVerificationReport {
            schema_version: "2.0".to_string(),
            status: "PASS".to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            model_id: manifest.model_id,
            model_revision: manifest.revision,
            model_license: manifest.license,
            model_file: manifest.model_file,
            vocab_file: manifest.vocab_file,
            model_bytes: manifest.model_bytes,
            vocab_bytes: manifest.vocab_bytes,
            model_sha256: manifest.sha256,
            vocab_sha256: manifest.vocab_sha256,
            embedding_dimensions: provider.dimensions(),
            tokenizer_type: manifest.tokenizer_type,
            max_seq_len: manifest.max_seq_len,
            pooling: manifest.pooling,
            normalize_l2: manifest.normalize_l2,
            execution_provider: manifest.execution_provider,
            ort_version: "ort-2.0.0-rc.15 (onnxruntime-1.29.0)".to_string(),
            real_dataset_version: real_ds.schema_version,
            real_dataset_sha256,
            cpu_threads: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            model_verify_and_init_ms,
            cold_inference_ms,
            warm_inference_p50_ms,
            batch_throughput_texts_per_sec: (synth_candidates.len() as f64)
                / (synth_emb_ms / 1000.0).max(1e-6),
            rss_before_model_mb,
            rss_after_model_load_mb,
            rss_after_inference_mb,
            peak_rss_mb: measure_peak_rss_mb(),
            datasets,
        };

        let evidence_dir = root.join("docs/release/v0.4/evidence");
        fs::create_dir_all(&evidence_dir).expect("create evidence dir");
        let evidence_path = evidence_dir.join("onnx-live-verification.json");
        fs::write(
            &evidence_path,
            serde_json::to_string_pretty(&report).expect("serialize live report"),
        )
        .expect("write onnx-live-verification.json");
        println!("Wrote {}", evidence_path.display());

        ExitCode::SUCCESS
    }
}

#[cfg(not(feature = "onnx"))]
mod live_impl {
    use super::*;

    pub fn run(enforce_live: bool) -> ExitCode {
        let msg = "[SKIP] v04_onnx_live_eval built without `--features onnx`";
        if enforce_live {
            eprintln!("ERROR: {}", msg);
            return ExitCode::from(1);
        }
        println!("{}", msg);
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let enforce_live = std::env::args().any(|a| a == "--enforce-live");
    live_impl::run(enforce_live)
}
