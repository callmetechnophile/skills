# Skill Router V0.4 — Ralph Loop Progress Ledger

**Branch:** `feat/v0.4-enterprise-local-models`  
**Base SHA:** `6db3b1232912014b13950b2ec9d1d25d722d55b2` (`feat/rust-core-v0.3`)  
**Execution Protocol:** Inspect → Design → Implement → Test → Review → Record → Repeat

---

## Iteration 0 — Initialization & Milestone 0 Kickoff
- **Task ID:** `V0.4-INIT`
- **Objective:** Create `feat/v0.4-enterprise-local-models` branch from `feat/rust-core-v0.3`, inspect V0.3 baseline, and initialize V0.4 Ralph Loop tracking artifacts.
- **Files Modified:**
  - `docs/architecture/V0.4_ENGINEERING_PLAN.md`
  - `docs/release/v0.4/PROGRESS.md`
  - `docs/release/v0.4/ACCEPTANCE_CRITERIA.md`
  - `docs/release/v0.4/DECISIONS.md`
- **Implementation Summary:** Created target branch `feat/v0.4-enterprise-local-models`, documented V0.4 modular boundaries (`CatalogueStore`, `RetrievalBackend`, `EmbeddingProvider`, `IndexBuilder`), and initialized acceptance tracking.
- **Tests Executed:** V0.3 baseline verified prior to branch creation (`46/46` Rust tests, `33/33` legacy archive tests).
- **Test Results:** PASS
- **Remaining Defects:** None.
- **Next Task:** `M0-BENCH` — Build `benchmarks/v0.4/` reproducible baseline & 1k/10k/100k retrieval benchmark suite.

## Iteration 1 — Milestone 0 (Baseline & 100k Benchmark Infrastructure)
- **Task ID:** `M0-BENCH`
- **Objective:** Implement reproducible retrieval-quality and scale benchmarks across 1k, 10k, and 100k synthetic skills (`seed = 42`).
- **Files Modified:**
  - `benchmarks/v0.4/README.md`
  - `benchmarks/v0.4/queries.json`
  - `benchmarks/v0.4/reports/v0.3-baseline.json`
  - `crates/router-core/Cargo.toml`
  - `crates/router-core/benches/v04_retrieval_benchmarks.rs`
- **Implementation Summary:** Implemented fixed-seed synthetic dataset generator, 20-query graded-relevance benchmark (`eval` + `tune` splits), `MRR@10`/`Recall@10`/`nDCG@10`, latency percentiles, JSON sync throughput, disk footprint, and Peak RSS measurement.
- **Tests Executed:** `cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench v04_retrieval_benchmarks`
- **Test Results:** PASS (`1k`: BM25 P95 `0.43ms` / Hybrid P95 `25.41ms` / RSS `10.2MB`; `10k`: BM25 P95 `4.65ms` / Hybrid P95 `247.15ms` / RSS `44.0MB`; `100k`: BM25 P95 `56.63ms` / Hybrid P95 `2437.29ms` / RSS `345.1MB`).
- **Remaining Defects:** None.
- **Next Task:** `M1-SQLITE` — Evaluate `rusqlite` vs `sqlx` and implement `CatalogueStore` + `SqliteCatalogueStore` with WAL, FTS5, migrations, and 100k tests.
