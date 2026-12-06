# Independent V0.4 Benchmark Review (Agent D)

- **100k Workload Check:** **PASS** — `v04_retrieval_benchmarks.rs` and `v04_sqlite_benchmarks.rs` both iterate `for &size in &[1_000usize, 10_000, 100_000]`, and both JSON outputs record `"corpus_size": 100000`.
- **Determinism Check:** **PASS** — Uses fixed `"seed": 42` from `benchmarks/v0.4/queries.json`.
- **Production Retrieval Path Check:** **PASS** — Exercises `LexicalMatcher`, `HybridRanker`, and `SqliteCatalogueStore` FTS5 bounded search.
- **Metrics & Separation Check:** **PASS** — MRR@10, Recall@10, nDCG@10, P50/P95/P99, Peak RSS, index/ingest time, throughput, and disk footprint are all measured and reported separately per engine; ONNX is honestly marked `NOT VERIFIED` locally (`ORT_DYLIB_PATH` / model not provisioned).
- **Noticeable Regression / Caveat Accurately Reported:** Bounded FTS5 (`candidate_limit = 200`) lowers 100k `mrr_at_10` (`0.800` vs `1.000`) and `recall_at_10` (`0.480` vs `0.800`) on `queries.json` compared to full-scan BM25, and increases P95/P99 tail latency (`302.21 ms` / `315.41 ms`) on SQLite FTS5 multi-term queries. Reported transparently without hiding outliers.
