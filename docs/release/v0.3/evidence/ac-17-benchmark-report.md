# RUST-AC-17: Performance Benchmark Report

- **Status:** **VERIFIED**
- **Commit SHA:** `a33bb0739d0b24fe2fb9023134e612c03c6b2ff2`
- **OS / Arch:** `windows` / `x86_64`
- **Rust Version:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Profile:** `release`
- **Command:** `cargo bench -p router-core -- --enforce-thresholds`

| Benchmark | Samples | Min (ms) | P50 (ms) | P95 (ms) | P99 (ms) | Max (ms) | Threshold (P95) | Result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Cold-start initialization | 100 | 0.058 | 0.079 | 0.144 | 0.299 | 0.299 | < 20.0 ms | **PASS** |
| BM25 search (10,000 skills) | 100 | 1.867 | 3.674 | 8.090 | 13.677 | 13.677 | < 50.0 ms | **PASS** |
