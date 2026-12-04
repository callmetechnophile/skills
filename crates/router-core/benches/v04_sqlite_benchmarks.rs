use router_core::{EnterpriseSearchOptions, SkillRouter};
use serde::{Deserialize, Serialize};
use skill_discovery::SqliteCatalogueStore;
use skill_registry::{CatalogueStore, SkillMetadata};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Deserialize)]
struct QueryDataset {
    seed: u64,
    queries: Vec<QueryEntry>,
}

#[derive(Debug, Deserialize)]
struct QueryEntry {
    query: String,
    relevant: HashMap<String, u32>,
}

#[derive(Debug, Serialize)]
struct SqliteScaleMetrics {
    corpus_size: usize,
    ingest_ms: f64,
    ingest_throughput_records_per_sec: f64,
    db_size_bytes: u64,
    fts_bounded_p50_ms: f64,
    fts_bounded_p95_ms: f64,
    fts_bounded_p99_ms: f64,
    mrr_at_10: f64,
    recall_at_10: f64,
    ndcg_at_10: f64,
    peak_rss_mb: f64,
}

#[derive(Debug, Serialize)]
struct SqliteBenchReport {
    milestone: String,
    engine: String,
    os: String,
    arch: String,
    candidate_limit: usize,
    scales: Vec<SqliteScaleMetrics>,
}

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

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or(manifest_dir)
}

fn build_synthetic_corpus(total_size: usize, seed: u64) -> Vec<SkillMetadata> {
    let specs = [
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
            "frontend react typescript hooks virtual dom rendering component state memoization jsx",
            "react frontend typescript",
        ),
        (
            "docker",
            "docker container dockerfile multi-stage build oci image layer caching compose runtime",
            "docker container oci",
        ),
        (
            "kubernetes",
            "kubernetes k8s helm deployment pod autoscaling horizontal scaler ingress service mesh",
            "kubernetes k8s helm",
        ),
        (
            "security",
            "oauth2 jwt cryptography vulnerability static scan secret leak detection prompt injection guard",
            "security oauth2 jwt",
        ),
        (
            "graphql",
            "graphql schema resolver apollo federation typed api query mutation subgraph",
            "graphql apollo schema",
        ),
        (
            "python",
            "python fastapi pydantic asyncio pytest packaging typed web api endpoint validation",
            "python fastapi asyncio",
        ),
        (
            "terraform",
            "terraform iac aws azure gcp cloud infrastructure declarative state module provisioning",
            "terraform iac aws",
        ),
        (
            "testing",
            "unit integration e2e mocking coverage assertions automated test suite regression verification",
            "testing e2e regression",
        ),
    ];

    let mut rng = XorShift64(seed);
    let mut skills = Vec::with_capacity(total_size);

    for (domain, desc, tags_str) in &specs {
        let tags: Vec<String> = tags_str.split_whitespace().map(|s| s.to_string()).collect();
        for rank in 1..=3 {
            let id = format!("gold-{}-{}", domain, rank);
            skills.push(SkillMetadata {
                id: id.clone(),
                name: format!("{} Specialist {}", domain, rank),
                slug: id,
                description: format!("Primary {} expertise: {}.", domain, desc),
                path: Some(format!(
                    "skills/synthetic/{}/gold-{}/SKILL.md",
                    domain, rank
                )),
                repository: Some(format!("acme/{}-skills", domain)),
                skill_directory: Some(format!("skills/{}", domain)),
                license: "Apache-2.0".to_string(),
                security_status: "approved".to_string(),
                verified: true,
                supported_agents: Some(vec!["antigravity".to_string(), "claude-code".to_string()]),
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
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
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
    0.0
}

fn main() {
    let root = repo_root();
    let raw =
        fs::read_to_string(root.join("benchmarks/v0.4/queries.json")).expect("read queries.json");
    let dataset: QueryDataset = serde_json::from_str(&raw).expect("parse queries.json");
    let candidate_limit = 200usize;

    let temp_dir = std::env::temp_dir().join(format!("v04_sqlite_bench_{}", std::process::id()));
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let router = SkillRouter::new(&root, true);

    let mut scales = Vec::new();
    for &size in &[1_000usize, 10_000, 100_000] {
        let db_path = temp_dir.join(format!("skills-{}.db", size));
        let corpus = build_synthetic_corpus(size, dataset.seed);

        let t_ing = Instant::now();
        {
            let mut store = SqliteCatalogueStore::open(&db_path).expect("open db");
            store.upsert_batch(&corpus).expect("upsert batch");
        }
        let ingest_ms = t_ing.elapsed().as_secs_f64() * 1000.0;
        let ingest_throughput_records_per_sec = size as f64 / (ingest_ms / 1000.0).max(1e-6);
        let db_size_bytes = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);

        drop(corpus); // Ensure corpus is not held in RAM during search!

        let opts = EnterpriseSearchOptions {
            db_path: Some(db_path.clone()),
            candidate_limit,
            limit: 10,
            use_ngram: true,
            ..Default::default()
        };

        // Warm-up query to separate cold SQLite page-cache load from steady-state latency
        if let Some(first_q) = dataset.queries.first() {
            let _ = router.search_catalogue(&first_q.query, &opts);
        }

        let mut lats = Vec::new();
        let (mut mrr_sum, mut rec_sum, mut ndcg_sum) = (0.0, 0.0, 0.0);
        let repeats = 3usize;
        for rep in 0..repeats {
            for q in &dataset.queries {
                let t0 = Instant::now();
                let res = router
                    .search_catalogue(&q.query, &opts)
                    .expect("search_catalogue");
                lats.push(t0.elapsed().as_secs_f64() * 1000.0);

                if rep == 0 {
                    let top_ids: Vec<String> =
                        res.results.iter().map(|r| r.skill.id.clone()).collect();
                    let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
                    mrr_sum += m;
                    rec_sum += r;
                    ndcg_sum += n;
                }
            }
        }
        lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let qn = dataset.queries.len() as f64;
        let m = SqliteScaleMetrics {
            corpus_size: size,
            ingest_ms,
            ingest_throughput_records_per_sec,
            db_size_bytes,
            fts_bounded_p50_ms: percentile(&lats, 0.50),
            fts_bounded_p95_ms: percentile(&lats, 0.95),
            fts_bounded_p99_ms: percentile(&lats, 0.99),
            mrr_at_10: mrr_sum / qn,
            recall_at_10: rec_sum / qn,
            ndcg_at_10: ndcg_sum / qn,
            peak_rss_mb: measure_peak_rss_mb(),
        };
        println!(
            "[SQLite {:>6}] Ingest={:.1}ms ({:.0} rec/s) DB={:.2}MB | Search P50={:.2}ms P95={:.2}ms | MRR@10={:.3} Rec@10={:.3} nDCG@10={:.3}",
            m.corpus_size,
            m.ingest_ms,
            m.ingest_throughput_records_per_sec,
            m.db_size_bytes as f64 / (1024.0 * 1024.0),
            m.fts_bounded_p50_ms,
            m.fts_bounded_p95_ms,
            m.mrr_at_10,
            m.recall_at_10,
            m.ndcg_at_10
        );
        scales.push(m);
        let _ = fs::remove_file(&db_path);
    }
    let _ = fs::remove_dir_all(&temp_dir);

    let report = SqliteBenchReport {
        milestone: "M3-SQLITE-FTS5-BOUNDED".to_string(),
        engine: "v0.4-sqlite-fts5-bounded-hybrid".to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        candidate_limit,
        scales,
    };

    let reports_dir = root.join("benchmarks/v0.4/reports");
    fs::create_dir_all(&reports_dir).expect("create reports dir");
    let report_path = reports_dir.join("v0.4-sqlite-fts5.json");
    fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).expect("serialize report"),
    )
    .expect("write sqlite bench report");
    println!("Wrote {}", report_path.display());
}
