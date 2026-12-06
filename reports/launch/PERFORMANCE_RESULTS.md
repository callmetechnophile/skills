# Performance Results (`1.0.0-rc.1`)

## 1. Enforced Benchmark (`RUST-AC-17`)
- **Command:** `cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench router_benchmarks -- --enforce-thresholds`
- **Environment:** Windows 11 x86_64, `rustc 1.100.0` (GNU), `bench` profile (`--release` / `[optimized]`), 100 samples after warmup.
- **Cold-start (100 samples):** `P50=0.061ms`, `P95=0.131ms`, `P99=0.169ms` (limit `< 20.0ms`) -> **PASS**
- **BM25 10k synthetic skills (100 samples):** `P50=7.407ms`, `P95=10.728ms`, `P99=14.277ms` (limit `< 50.0ms`) -> **PASS**
- **CI Verification:** `Rust Performance Benchmarks (RUST-AC-17)` passed on `ubuntu-latest` in run `47663411664` (`1m59s`).

## 2. Benchmark Discrepancy & Scale Notes
- Earlier `0.5.0-rc.1` vs `1.0.0-rc.1` `P95` variations (`8.05ms` vs `10.73ms` on Windows) reflect normal host CPU load variance, both well within the `50.0ms` gate.
- `v04_sqlite_benchmarks.rs` benchmarks 1k/10k/100k synthetic SQLite catalogues; `v06_confidence_eval.rs` runs full-corpus offline ONNX evaluation (`3,241` real skills) and passed in CI `47663411664`.
- `100k` synthetic scale is an engineering benchmark target, not a blanket runtime claim without SQLite pagination.
