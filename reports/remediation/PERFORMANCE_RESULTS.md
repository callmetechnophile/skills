# Performance Results — Skill Router

## Measured Corpora & Benchmarks
1. **RUST-AC-17 Enforced Benchmarks (`router_benchmarks --enforce-thresholds`):**
   - Cold-start (100 samples): `P50 = 0.060 ms`, `P95 = 0.149 ms`, `P99 = 0.512 ms` (limit `< 20.0 ms`) — **PASS**.
   - BM25 10k synthetic catalogue (100 samples): `P50 = 5.748 ms`, `P95 = 7.252 ms`, `P99 = 8.323 ms` (limit `< 50.0 ms`) — **PASS**.
2. **3,241-Skill Corpus Offline ONNX + Fallback (`v06_confidence_eval` in Linux CI `47629814719`):**
   - Cold embedding compute (`all-MiniLM-L6-v2`, batch 16): `40,312.06 ms` (`40.31 s`), Peak RSS (`VmHWM`): `220.96 MB` (within `512 MB` budget).
   - Query Latency (`tune` / `eval`):
     - `neural_only`: `P50 = 9.62–10.53 ms`, `P95 = 10.70–12.18 ms`, `P99 = 12.16–13.17 ms`
     - `hybrid_calibrated_w035`: `P50 = 10.12–10.71 ms`, `P95 = 11.44–11.90 ms`, `P99 = 11.74–12.06 ms`
     - `hybrid_calibrated_w065`: `P50 = 9.83–10.57 ms`, `P95 = 10.77–11.37 ms`, `P99 = 10.92–11.83 ms`
     - `bm25_fallback`: `P50 = 4.00–4.34 ms`, `P95 = 4.31–4.75 ms`, `P99 = 4.37–4.80 ms`
     - `3gram_fallback`: `P50 = 50.85–50.98 ms`, `P95 = 52.18–63.61 ms`, `P99 = 52.45–70.68 ms`

## Scale Boundaries (Measured vs. Untested)
- `3,241` real skills: **Measured** (ONNX + BM25 + 3-gram).
- `10,000` synthetic skills: **Measured** (BM25 `router_benchmarks`).
- `100,000` skills: **NOT TESTED** — not claimed as supported without empirical benchmarking.
