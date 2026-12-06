use std::process::ExitCode;

#[cfg(feature = "onnx")]
mod impl_cold {
    use serde::Serialize;
    use skill_discovery::SqliteCatalogueStore;
    use skill_ranking::{
        EmbeddingProvider, ModelManager, OnnxEmbeddingProvider, DEFAULT_INDEX_BATCH_SIZE,
        MAX_SEQ_LEN,
    };
    use skill_registry::{CatalogueStore, LocalRegistry, StoredEmbedding};
    use std::fs;
    use std::path::PathBuf;
    #[allow(unused_imports)]
    use std::process::{Command, ExitCode};
    use std::time::Instant;

    #[derive(Debug, Serialize)]
    struct ColdBaselineReport {
        schema_version: String,
        milestone: String,
        os: String,
        arch: String,
        cpu_threads: usize,
        model_id: String,
        model_revision: String,
        model_sha256: String,
        vocab_sha256: String,
        ort_version: String,
        batch_size: usize,
        max_seq_len: usize,
        catalogue_size: usize,
        cache_state: String,
        rss_baseline_mb: f64,
        model_init_ms: f64,
        rss_after_model_load_mb: f64,
        cold_single_query_ms: f64,
        warm_single_query_p50_ms: f64,
        rss_after_single_query_mb: f64,
        sqlite_index_ms: f64,
        rss_after_sqlite_index_mb: f64,
        cold_embedding_compute_ms: f64,
        batch_throughput_texts_per_sec: f64,
        sqlite_cache_read_ms: f64,
        db_size_bytes: u64,
        peak_rss_mb: f64,
    }

    fn repo_root() -> PathBuf {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or(manifest_dir)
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
            #[repr(C)]
            struct Rusage {
                _ru_utime: [u8; 16],
                _ru_stime: [u8; 16],
                ru_maxrss: i64,
                _rest: [i64; 13],
            }
            extern "C" {
                fn getrusage(who: i32, usage: *mut Rusage) -> i32;
            }
            const RUSAGE_SELF: i32 = 0;
            let mut usage = std::mem::MaybeUninit::<Rusage>::zeroed();
            // SAFETY: `Rusage` matches Darwin's `struct rusage` layout and is zero-initialized.
            let rc = unsafe { getrusage(RUSAGE_SELF, usage.as_mut_ptr()) };
            if rc == 0 {
                let usage = unsafe { usage.assume_init() };
                if usage.ru_maxrss > 0 {
                    return (usage.ru_maxrss as f64) / (1024.0 * 1024.0);
                }
            }
            return -1.0;
        }
        #[allow(unreachable_code)]
        0.0
    }

    pub fn run(enforce_live: bool, out_name: &str) -> ExitCode {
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

        let rss_baseline_mb = measure_peak_rss_mb();
        let t_init = Instant::now();
        let manifest = ModelManager::verify_model(&model_dir).expect("verify model");
        let provider = OnnxEmbeddingProvider::load(&model_dir).expect("load onnx provider");
        let model_init_ms = t_init.elapsed().as_secs_f64() * 1000.0;
        let rss_after_model_load_mb = measure_peak_rss_mb();

        let t_cold = Instant::now();
        let _ = provider
            .embed_one("postgresql query optimization indexing")
            .expect("cold query");
        let cold_single_query_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

        let mut warm_lats = Vec::with_capacity(10);
        for _ in 0..10 {
            let tw = Instant::now();
            let _ = provider
                .embed_one("rust async tokio concurrency")
                .expect("warm query");
            warm_lats.push(tw.elapsed().as_secs_f64() * 1000.0);
        }
        warm_lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let warm_single_query_p50_ms = warm_lats[4];
        let rss_after_single_query_mb = measure_peak_rss_mb();

        let temp_dir = std::env::temp_dir().join(format!("v05_cold_base_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db_path = temp_dir.join("cold.db");

        let local_reg = LocalRegistry::new(&root);
        let skills = local_reg.get_all_skills();
        let catalogue_size = skills.len();

        let mut store = SqliteCatalogueStore::open(&db_path).expect("open clean db");
        let t_idx = Instant::now();
        store.upsert_batch(&skills).expect("upsert skills");
        let sqlite_index_ms = t_idx.elapsed().as_secs_f64() * 1000.0;
        let rss_after_sqlite_index_mb = measure_peak_rss_mb();

        let t_emb = Instant::now();
        let dims = provider.dimensions();
        for chunk in skills.chunks(DEFAULT_INDEX_BATCH_SIZE) {
            let texts: Vec<String> = chunk
                .iter()
                .map(|s| format!("{} {}", s.name, s.description))
                .collect();
            let refs: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
            let vecs = provider.embed_batch(&refs).expect("embed_batch");
            let mut chunk_records: Vec<StoredEmbedding> = Vec::with_capacity(vecs.len());
            for (sk, vec) in chunk.iter().zip(vecs) {
                chunk_records.push(StoredEmbedding {
                    skill_id: sk.id.clone(),
                    model_id: manifest.model_id.clone(),
                    dims,
                    vector: vec,
                    content_sha256: String::new(),
                });
            }
            store
                .upsert_embeddings_batch(&chunk_records)
                .expect("upsert embeddings chunk");
        }
        let cold_embedding_compute_ms = t_emb.elapsed().as_secs_f64() * 1000.0;
        let batch_throughput_texts_per_sec =
            catalogue_size as f64 / (cold_embedding_compute_ms / 1000.0).max(1e-6);

        let ids: Vec<String> = skills.iter().map(|s| s.id.clone()).collect();
        let t_read = Instant::now();
        let _ = store
            .get_embeddings_for_ids(&ids, &manifest.model_id)
            .expect("read cached embeddings");
        let sqlite_cache_read_ms = t_read.elapsed().as_secs_f64() * 1000.0;

        let db_size_bytes = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        let peak_rss_mb = measure_peak_rss_mb();
        let _ = fs::remove_dir_all(&temp_dir);

        let report = ColdBaselineReport {
            schema_version: "1.0".to_string(),
            milestone: "V0.5-COLD-ONNX-BASELINE".to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_threads: std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            model_id: manifest.model_id,
            model_revision: manifest.revision,
            model_sha256: manifest.sha256,
            vocab_sha256: manifest.vocab_sha256,
            ort_version: "ort-2.0.0-rc.15 (onnxruntime-1.29.0)".to_string(),
            batch_size: DEFAULT_INDEX_BATCH_SIZE,
            max_seq_len: MAX_SEQ_LEN,
            catalogue_size,
            cache_state: "clean-cold-cache".to_string(),
            rss_baseline_mb,
            model_init_ms,
            rss_after_model_load_mb,
            cold_single_query_ms,
            warm_single_query_p50_ms,
            rss_after_single_query_mb,
            sqlite_index_ms,
            rss_after_sqlite_index_mb,
            cold_embedding_compute_ms,
            batch_throughput_texts_per_sec,
            sqlite_cache_read_ms,
            db_size_bytes,
            peak_rss_mb,
        };

        let out_dir = root.join("docs/release/v0.5/evidence");
        fs::create_dir_all(&out_dir).expect("create v0.5 evidence dir");
        let out_path = out_dir.join(out_name);
        fs::write(
            &out_path,
            serde_json::to_string_pretty(&report).expect("serialize cold baseline"),
        )
        .expect("write cold baseline json");
        println!(
            "Cold baseline ({} skills): compute={:.1}ms ({:.2} texts/s), peak_rss={:.1}MB -> {}",
            catalogue_size,
            cold_embedding_compute_ms,
            batch_throughput_texts_per_sec,
            peak_rss_mb,
            out_path.display()
        );
        ExitCode::SUCCESS
    }
}

#[cfg(not(feature = "onnx"))]
mod impl_cold {
    use super::*;
    pub fn run(enforce_live: bool, _out_name: &str) -> ExitCode {
        if enforce_live {
            eprintln!("ERROR: built without --features onnx");
            return ExitCode::from(1);
        }
        println!("[SKIP] v05_cold_onnx_baseline built without --features onnx");
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let enforce_live = args.iter().any(|a| a == "--enforce-live");
    let out_name = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| w[1].as_str())
        .unwrap_or("m2-cold-onnx-current.json");
    impl_cold::run(enforce_live, out_name)
}
