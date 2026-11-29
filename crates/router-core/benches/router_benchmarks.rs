use router_core::SkillRouter;
use serde::Serialize;
use skill_ranking::LexicalMatcher;
use skill_registry::SkillMetadata;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const CORPUS_SIZE: usize = 10_000;
const COLD_START_WARMUP: usize = 5;
const COLD_START_SAMPLES: usize = 100;
const BM25_WARMUP: usize = 5;
const BM25_REPEATS: usize = 5;

const COLD_START_P95_LIMIT_MS: f64 = 20.0;
const BM25_P95_LIMIT_MS: f64 = 50.0;

#[derive(Serialize)]
struct PercentileStats {
    sample_count: usize,
    min_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    mean_ms: f64,
    throughput_ops_per_sec: f64,
}

#[derive(Serialize)]
struct BenchmarkReport {
    criterion: String,
    status: String,
    commit_sha: String,
    os: String,
    arch: String,
    rust_version: String,
    profile: String,
    benchmark_command: String,
    cold_start_definition: String,
    cold_start_warmup_samples: usize,
    cold_start_threshold_p95_ms: f64,
    cold_start_passed: bool,
    cold_start: PercentileStats,
    bm25_corpus_size: usize,
    bm25_index_residency: String,
    bm25_corpus_build_ms: f64,
    bm25_query_count: usize,
    bm25_warmup_samples: usize,
    bm25_threshold_p95_ms: f64,
    bm25_passed: bool,
    bm25_search: PercentileStats,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((p / 100.0) * (sorted.len() - 1) as f64).ceil() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn compute_stats(mut samples_ms: Vec<f64>) -> PercentileStats {
    samples_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples_ms.len();
    let sum: f64 = samples_ms.iter().sum();
    let mean_ms = if n > 0 { sum / n as f64 } else { 0.0 };
    let throughput = if sum > 0.0 {
        (n as f64) / (sum / 1000.0)
    } else {
        0.0
    };
    PercentileStats {
        sample_count: n,
        min_ms: samples_ms.first().copied().unwrap_or(0.0),
        p50_ms: percentile(&samples_ms, 50.0),
        p95_ms: percentile(&samples_ms, 95.0),
        p99_ms: percentile(&samples_ms, 99.0),
        max_ms: samples_ms.last().copied().unwrap_or(0.0),
        mean_ms,
        throughput_ops_per_sec: throughput,
    }
}

fn build_deterministic_corpus(n: usize) -> Vec<SkillMetadata> {
    let domains = [
        (
            "rust",
            "systems programming memory safety cargo async tokio",
        ),
        (
            "postgres",
            "postgresql sql query optimization indexing vacuum",
        ),
        (
            "react",
            "frontend typescript hooks jsx virtual dom rendering",
        ),
        (
            "docker",
            "container dockerfile compose multi-stage build image",
        ),
        ("kubernetes", "k8s helm deployment pod autoscaling ingress"),
        (
            "security",
            "oauth2 jwt cryptography vulnerability static scan",
        ),
        (
            "graphql",
            "schema resolver federation apollo mutation query",
        ),
        ("python", "fastapi pydantic asyncio pytest packaging poetry"),
        ("terraform", "iac aws azure gcp state module provisioning"),
        (
            "testing",
            "unit integration e2e mocking coverage assertions",
        ),
    ];

    (0..n)
        .map(|i| {
            let (domain, keywords) = domains[i % domains.len()];
            let tier = i / domains.len();
            SkillMetadata {
                id: format!("bench:{}-{:05}", domain, i),
                name: format!("{}-specialist-{:05}", domain, i),
                slug: format!("{}-specialist-{:05}", domain, i),
                description: format!(
                    "Automated engineering skill #{} for {} workflows covering {} (tier {}).",
                    i, domain, keywords, tier
                ),
                path: Some(format!("skills/bench/{}/{:05}/SKILL.md", domain, i)),
                repository: Some(format!("bench-org/{}-skills", domain)),
                skill_directory: Some(format!("skills/{}-{:05}", domain, i)),
                license: "Apache-2.0".to_string(),
                security_status: "approved-local".to_string(),
                verified: true,
                supported_agents: Some(vec!["antigravity".to_string(), "claude-code".to_string()]),
                tags: vec![domain.to_string(), format!("tier-{}", tier % 10)],
                stars: (i as u64 % 500) + 1,
                registry: "local".to_string(),
                source: Some("local".to_string()),
            }
        })
        .collect()
}

fn query_corpus() -> Vec<&'static str> {
    vec![
        // Common single-term queries
        "postgres",
        "rust",
        "react",
        "docker",
        "security",
        // Multi-term realistic queries
        "postgresql query optimization indexing",
        "rust async tokio memory safety",
        "kubernetes helm deployment ingress",
        "oauth2 jwt vulnerability static scan",
        "fastapi pydantic asyncio pytest",
        "terraform aws state module provisioning",
        "frontend typescript hooks rendering",
        "container dockerfile multi-stage build",
        "graphql schema resolver federation",
        "unit integration e2e coverage",
        // Rare / specific queries
        "specialist-09999",
        "tier-7 vacuum",
        "apollo mutation tier-3",
        // No-result / out-of-vocabulary queries
        "quantum-entanglement-hypervisor-xyz",
        "nonexistent-cobol-mainframe-99999",
    ]
}

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or(manifest_dir)
}

fn git_sha(root: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn rustc_version() -> String {
    Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let enforce = args.iter().any(|a| a == "--enforce-thresholds");
    let root = repo_root();

    // Ensure tokio runtime can build reqwest client cleanly during SkillRouter::new
    let _rt = tokio::runtime::Runtime::new().expect("tokio runtime");

    // ── Benchmark A: Cold-start initialization ─────────────────────────────────
    for _ in 0..COLD_START_WARMUP {
        let router = SkillRouter::new(&root, true);
        let skills = router.local_registry.get_all_skills();
        let triage = router.sort("Fix authentication failures in Postgres", None);
        black_box((skills.len(), triage.is_ok()));
    }

    let mut cold_samples_ms = Vec::with_capacity(COLD_START_SAMPLES);
    for _ in 0..COLD_START_SAMPLES {
        let t0 = Instant::now();
        let router = SkillRouter::new(&root, true);
        let skills = router.local_registry.get_all_skills();
        let triage = router.sort("Fix authentication failures in Postgres", None);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        black_box((skills.len(), triage.is_ok()));
        cold_samples_ms.push(elapsed_ms);
    }
    let cold_stats = compute_stats(cold_samples_ms);
    let cold_passed = cold_stats.p95_ms < COLD_START_P95_LIMIT_MS;

    // ── Benchmark B: BM25 search over 10,000 skills ────────────────────────────
    let t_corpus = Instant::now();
    let corpus = build_deterministic_corpus(CORPUS_SIZE);
    let corpus_build_ms = t_corpus.elapsed().as_secs_f64() * 1000.0;

    let matcher = LexicalMatcher::default();
    let queries = query_corpus();

    for q in queries.iter().take(BM25_WARMUP) {
        let res = matcher.compute_bm25_scores(&corpus, q);
        black_box(res.len());
    }

    let mut bm25_samples_ms = Vec::with_capacity(queries.len() * BM25_REPEATS);
    for _ in 0..BM25_REPEATS {
        for q in &queries {
            let t0 = Instant::now();
            let res = matcher.compute_bm25_scores(&corpus, q);
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            black_box(res.len());
            bm25_samples_ms.push(elapsed_ms);
        }
    }
    let bm25_stats = compute_stats(bm25_samples_ms);
    let bm25_passed = bm25_stats.p95_ms < BM25_P95_LIMIT_MS;

    let status = if cold_passed && bm25_passed {
        "VERIFIED"
    } else {
        "FAIL"
    };

    let report = BenchmarkReport {
        criterion: "RUST-AC-17".to_string(),
        status: status.to_string(),
        commit_sha: git_sha(&root),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        rust_version: rustc_version(),
        profile: if cfg!(debug_assertions) {
            "debug".to_string()
        } else {
            "release".to_string()
        },
        benchmark_command: "cargo bench -p router-core -- --enforce-thresholds".to_string(),
        cold_start_definition:
            "Fresh SkillRouter::new(root, true) + LocalRegistry::get_all_skills() + SkillRouter::sort()"
                .to_string(),
        cold_start_warmup_samples: COLD_START_WARMUP,
        cold_start_threshold_p95_ms: COLD_START_P95_LIMIT_MS,
        cold_start_passed: cold_passed,
        cold_start: cold_stats,
        bm25_corpus_size: corpus.len(),
        bm25_index_residency: "memory-resident".to_string(),
        bm25_corpus_build_ms: corpus_build_ms,
        bm25_query_count: queries.len(),
        bm25_warmup_samples: BM25_WARMUP,
        bm25_threshold_p95_ms: BM25_P95_LIMIT_MS,
        bm25_passed,
        bm25_search: bm25_stats,
    };

    let evidence_dir = root.join("docs/release/v0.3/evidence");
    let _ = std::fs::create_dir_all(&evidence_dir);
    let json_path = evidence_dir.join("ac-17-benchmark-report.json");
    std::fs::write(
        &json_path,
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .expect("write ac-17-benchmark-report.json");

    let md = format!(
        "# RUST-AC-17: Performance Benchmark Report\n\n\
        - **Status:** **{}**\n\
        - **Commit SHA:** `{}`\n\
        - **OS / Arch:** `{}` / `{}`\n\
        - **Rust Version:** `{}`\n\
        - **Profile:** `{}`\n\
        - **Command:** `{}`\n\n\
        | Benchmark | Samples | Min (ms) | P50 (ms) | P95 (ms) | P99 (ms) | Max (ms) | Threshold (P95) | Result |\n\
        |---|---:|---:|---:|---:|---:|---:|---:|---|\n\
        | Cold-start initialization | {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | < {:.1} ms | **{}** |\n\
        | BM25 search (10,000 skills) | {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | < {:.1} ms | **{}** |\n",
        report.status,
        report.commit_sha,
        report.os,
        report.arch,
        report.rust_version,
        report.profile,
        report.benchmark_command,
        report.cold_start.sample_count,
        report.cold_start.min_ms,
        report.cold_start.p50_ms,
        report.cold_start.p95_ms,
        report.cold_start.p99_ms,
        report.cold_start.max_ms,
        report.cold_start_threshold_p95_ms,
        if report.cold_start_passed { "PASS" } else { "FAIL" },
        report.bm25_search.sample_count,
        report.bm25_search.min_ms,
        report.bm25_search.p50_ms,
        report.bm25_search.p95_ms,
        report.bm25_search.p99_ms,
        report.bm25_search.max_ms,
        report.bm25_threshold_p95_ms,
        if report.bm25_passed { "PASS" } else { "FAIL" },
    );
    std::fs::write(evidence_dir.join("ac-17-benchmark-report.md"), md)
        .expect("write ac-17-benchmark-report.md");

    println!("=== RUST-AC-17 BENCHMARK RESULTS ({}) ===", report.profile);
    println!(
        "Cold-start ({} samples): P50={:.3}ms P95={:.3}ms P99={:.3}ms (limit < {:.1}ms) -> {}",
        report.cold_start.sample_count,
        report.cold_start.p50_ms,
        report.cold_start.p95_ms,
        report.cold_start.p99_ms,
        report.cold_start_threshold_p95_ms,
        if report.cold_start_passed {
            "PASS"
        } else {
            "FAIL"
        }
    );
    println!(
        "BM25 10k ({} samples):   P50={:.3}ms P95={:.3}ms P99={:.3}ms (limit < {:.1}ms) -> {}",
        report.bm25_search.sample_count,
        report.bm25_search.p50_ms,
        report.bm25_search.p95_ms,
        report.bm25_search.p99_ms,
        report.bm25_threshold_p95_ms,
        if report.bm25_passed { "PASS" } else { "FAIL" }
    );

    if enforce && (!cold_passed || !bm25_passed) {
        std::process::exit(1);
    }
}
