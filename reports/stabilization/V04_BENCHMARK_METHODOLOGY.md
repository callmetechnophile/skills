# V0.4 100k Benchmark Methodology (Agent B)

- **Benchmarks Audited:**
  - `crates/router-core/benches/v04_retrieval_benchmarks.rs` (in-memory BM25, 3-gram, and hybrid baseline across `1,000`, `10,000`, and `100,000` skills)
  - `crates/router-core/benches/v04_sqlite_benchmarks.rs` (persistent SQLite FTS5 bounded `candidate_limit = 200` + hybrid reranking across `1,000`, `10,000`, and `100,000` skills)
- **Dataset & Determinism:**
  - `benchmarks/v0.4/queries.json` (`seed: 42`, `dataset_type: "synthetic-fixed-seed"`, `20` graded queries across 10 technical domains with `rel in {0, 1, 2}`).
  - Synthetic 1k/10k/100k corpora are deterministically generated from seed `42` with varied descriptions, tags, domains, and near-duplicate entries (not identical repeated records).
- **Production Retrieval Paths Measured:**
  - `v04_retrieval_benchmarks`: `LexicalMatcher`, `EmbeddingMatcher`, `HybridRanker`.
  - `v04_sqlite_benchmarks`: `SqliteCatalogueStore` FTS5 bounded candidate selection (`<= 200`) + `HybridRanker` reranking.
  - ONNX neural retrieval (`--features onnx`): **NOT VERIFIED** locally because `ORT_DYLIB_PATH` and local `all-MiniLM-L6-v2` weights are not provisioned on this machine.
- **Methodology Limitations:**
  - `queries.json` is a 20-query synthetic relevance set (not production user logs).
  - Measured values are baseline evidence, not post-hoc pass/fail thresholds.
