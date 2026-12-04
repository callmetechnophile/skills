# RUST-AC-17: Performance Benchmark Report

- **Status:** **VERIFIED**
- **Commit SHA:** `579a7cb03b70fd72207f9c090a48371e81ed830c`
- **OS / Arch:** `windows` / `x86_64`
- **Rust Version:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Profile:** `release`
- **Command:** `cargo bench -p router-core -- --enforce-thresholds`

| Benchmark | Samples | Min (ms) | P50 (ms) | P95 (ms) | P99 (ms) | Max (ms) | Threshold (P95) | Result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Cold-start initialization | 100 | 0.056 | 0.057 | 0.140 | 0.238 | 0.238 | < 20.0 ms | **PASS** |
| BM25 search (10,000 skills) | 100 | 1.785 | 2.729 | 5.505 | 6.430 | 6.430 | < 50.0 ms | **PASS** |
