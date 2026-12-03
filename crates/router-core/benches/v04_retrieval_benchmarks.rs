use serde::{Deserialize, Serialize};
use skill_ranking::{EmbeddingMatcher, HybridRanker, LexicalMatcher};
use skill_registry::SkillMetadata;
use std::collections::HashMap;
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::process::Command;
use std::time::Instant;

#[derive(Debug, Deserialize)]
struct QueryDataset {
    #[allow(dead_code)]
    schema_version: String,
    dataset_type: String,
    seed: u64,
    queries: Vec<QueryEntry>,
}

#[derive(Debug, Deserialize)]
struct QueryEntry {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    split: String,
    #[allow(dead_code)]
    domain: String,
    query: String,
    relevant: HashMap<String, u32>,
}

#[derive(Debug, Serialize)]
struct ScaleMetrics {
    corpus_size: usize,
    dataset_type: String,
    seed: u64,
    index_construction_ms: f64,
    sync_throughput_records_per_sec: f64,
    disk_footprint_bytes: u64,
    bm25_mrr_at_10: f64,
    bm25_recall_at_10: f64,
    bm25_ndcg_at_10: f64,
    bm25_p50_ms: f64,
    bm25_p95_ms: f64,
    bm25_p99_ms: f64,
    hybrid_mrr_at_10: f64,
    hybrid_recall_at_10: f64,
    hybrid_ndcg_at_10: f64,
    hybrid_p50_ms: f64,
    hybrid_p95_ms: f64,
    hybrid_p99_ms: f64,
    ngram_mrr_at_10: f64,
    ngram_recall_at_10: f64,
    ngram_ndcg_at_10: f64,
    peak_rss_mb: f64,
}

#[derive(Debug, Serialize)]
struct BaselineReport {
    milestone: String,
    engine: String,
    os: String,
    arch: String,
    query_count: usize,
    scales: Vec<ScaleMetrics>,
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
    ]
}

fn build_synthetic_corpus(total_size: usize, seed: u64) -> Vec<SkillMetadata> {
    let specs = domain_specs();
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

    // MRR@10
    let mut mrr = 0.0;
    for (idx, id) in top_k.iter().enumerate() {
        if relevant.get(*id).copied().unwrap_or(0) > 0 {
            mrr = 1.0 / ((idx + 1) as f64);
            break;
        }
    }

    // Recall@10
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

    // nDCG@10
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

fn benchmark_scale(size: usize, dataset: &QueryDataset, temp_dir: &Path) -> ScaleMetrics {
    let t_build = Instant::now();
    let corpus = build_synthetic_corpus(size, dataset.seed);
    let index_construction_ms = t_build.elapsed().as_secs_f64() * 1000.0;

    // Measure JSON catalog sync/serialization throughput & disk footprint
    let json_path = temp_dir.join(format!("synthetic-{}.json", size));
    let t_sync = Instant::now();
    let serialized = serde_json::to_vec(&corpus).expect("serialize corpus");
    fs::write(&json_path, &serialized).expect("write corpus");
    let read_back = fs::read(&json_path).expect("read corpus");
    let parsed: Vec<SkillMetadata> = serde_json::from_slice(&read_back).expect("parse corpus");
    black_box(parsed.len());
    let sync_secs = t_sync.elapsed().as_secs_f64().max(1e-6);
    let sync_throughput_records_per_sec = size as f64 / sync_secs;
    let disk_footprint_bytes = fs::metadata(&json_path).map(|m| m.len()).unwrap_or(0);
    let _ = fs::remove_file(&json_path);

    let matcher = LexicalMatcher::default();
    let emb_matcher = EmbeddingMatcher;
    let hybrid_ranker = HybridRanker::new("antigravity");

    // 1. BM25
    let mut bm25_lats = Vec::new();
    let (mut bm25_mrr, mut bm25_rec, mut bm25_ndcg) = (0.0, 0.0, 0.0);
    for q in &dataset.queries {
        let t0 = Instant::now();
        let scores = matcher.compute_bm25_scores(&corpus, &q.query);
        let mut idx_scores: Vec<(usize, f32)> = scores.into_iter().enumerate().collect();
        idx_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let lat = t0.elapsed().as_secs_f64() * 1000.0;
        bm25_lats.push(lat);

        let top_ids: Vec<String> = idx_scores
            .iter()
            .take(10)
            .map(|(i, _)| corpus[*i].id.clone())
            .collect();
        let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
        bm25_mrr += m;
        bm25_rec += r;
        bm25_ndcg += n;
    }
    bm25_lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // 2. 3-gram semantic only
    let (mut ng_mrr, mut ng_rec, mut ng_ndcg) = (0.0, 0.0, 0.0);
    for q in &dataset.queries {
        let mut sims = emb_matcher.compute_similarity(&corpus, &q.query);
        sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_ids: Vec<String> = sims.iter().take(10).map(|(s, _)| s.id.clone()).collect();
        let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
        ng_mrr += m;
        ng_rec += r;
        ng_ndcg += n;
    }

    // 3. V0.3 HybridRanker
    let mut hy_lats = Vec::new();
    let (mut hy_mrr, mut hy_rec, mut hy_ndcg) = (0.0, 0.0, 0.0);
    for q in &dataset.queries {
        let t0 = Instant::now();
        let res = hybrid_ranker.rank(&corpus, &q.query, Some("antigravity"), false);
        let lat = t0.elapsed().as_secs_f64() * 1000.0;
        hy_lats.push(lat);

        let top_ids: Vec<String> = res
            .ranked
            .iter()
            .take(10)
            .map(|r| r.skill.id.clone())
            .collect();
        let (m, r, n) = eval_metrics(&top_ids, &q.relevant);
        hy_mrr += m;
        hy_rec += r;
        hy_ndcg += n;
    }
    hy_lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let qn = dataset.queries.len() as f64;
    ScaleMetrics {
        corpus_size: size,
        dataset_type: dataset.dataset_type.clone(),
        seed: dataset.seed,
        index_construction_ms,
        sync_throughput_records_per_sec,
        disk_footprint_bytes,
        bm25_mrr_at_10: bm25_mrr / qn,
        bm25_recall_at_10: bm25_rec / qn,
        bm25_ndcg_at_10: bm25_ndcg / qn,
        bm25_p50_ms: percentile(&bm25_lats, 0.50),
        bm25_p95_ms: percentile(&bm25_lats, 0.95),
        bm25_p99_ms: percentile(&bm25_lats, 0.99),
        hybrid_mrr_at_10: hy_mrr / qn,
        hybrid_recall_at_10: hy_rec / qn,
        hybrid_ndcg_at_10: hy_ndcg / qn,
        hybrid_p50_ms: percentile(&hy_lats, 0.50),
        hybrid_p95_ms: percentile(&hy_lats, 0.95),
        hybrid_p99_ms: percentile(&hy_lats, 0.99),
        ngram_mrr_at_10: ng_mrr / qn,
        ngram_recall_at_10: ng_rec / qn,
        ngram_ndcg_at_10: ng_ndcg / qn,
        peak_rss_mb: measure_peak_rss_mb(),
    }
}

fn main() {
    let root = repo_root();
    let queries_path = root.join("benchmarks/v0.4/queries.json");
    let raw = fs::read_to_string(&queries_path).expect("read benchmarks/v0.4/queries.json");
    let dataset: QueryDataset = serde_json::from_str(&raw).expect("parse queries.json");

    let temp_dir = std::env::temp_dir().join(format!("v04_bench_{}", std::process::id()));
    fs::create_dir_all(&temp_dir).expect("create temp dir");

    let mut scales = Vec::new();
    for &size in &[1_000usize, 10_000, 100_000] {
        let m = benchmark_scale(size, &dataset, &temp_dir);
        println!(
            "[Scale {:>6}] BM25: MRR@10={:.3} Rec@10={:.3} nDCG@10={:.3} P95={:.2}ms | Hybrid: MRR@10={:.3} P95={:.2}ms | RSS={:.1}MB",
            m.corpus_size,
            m.bm25_mrr_at_10,
            m.bm25_recall_at_10,
            m.bm25_ndcg_at_10,
            m.bm25_p95_ms,
            m.hybrid_mrr_at_10,
            m.hybrid_p95_ms,
            m.peak_rss_mb
        );
        scales.push(m);
    }
    let _ = fs::remove_dir_all(&temp_dir);

    let report = BaselineReport {
        milestone: "M0-V0.3-BASELINE".to_string(),
        engine: "v0.3-bm25-3gram".to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        query_count: dataset.queries.len(),
        scales,
    };

    let reports_dir = root.join("benchmarks/v0.4/reports");
    fs::create_dir_all(&reports_dir).expect("create reports dir");
    let report_path = reports_dir.join("v0.3-baseline.json");
    fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).expect("serialize report"),
    )
    .expect("write baseline report");
    println!("Wrote {}", report_path.display());
}
