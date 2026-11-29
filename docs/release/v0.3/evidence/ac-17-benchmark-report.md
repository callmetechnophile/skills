# RUST-AC-17: Performance Benchmark Report

- **Status:** **VERIFIED**
- **Commit SHA:** `69f2a57ed7eafd0ddd3c4ffaa52c2da6acf515e6`
- **OS / Arch:** `windows` / `x86_64`
- **Rust Version:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Profile:** `release`
- **Command:** `cargo bench -p router-core -- --enforce-thresholds`

| Benchmark | Samples | Min (ms) | P50 (ms) | P95 (ms) | P99 (ms) | Max (ms) | Threshold (P95) | Result |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Cold-start initialization | 100 | 1.537 | 2.281 | 3.189 | 3.810 | 3.810 | < 20.0 ms | **PASS** |
| BM25 search (10,000 skills) | 100 | 3.497 | 6.846 | 8.175 | 9.430 | 9.430 | < 50.0 ms | **PASS** |
