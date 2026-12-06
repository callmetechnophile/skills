# Issue #3 — V0.4 Enterprise-Scale Catalogue & Neural Retrieval Status (Agent B)

**Issue:** `#3` (`OPEN`) — `V0.4: enterprise-scale local catalogue and neural retrieval`  
**Decision:** All core V0.4 100k BM25 & SQLite FTS5 benchmark evidence is now executed and committed ([V04_BENCHMARK_RESULTS.md](V04_BENCHMARK_RESULTS.md)). Optional 100k ONNX neural retrieval remains `NOT VERIFIED` locally (`ORT_DYLIB_PATH` / model unprovisioned; Linux offline ONNX CI covers V0.6 corpus).

## Requirement Classification
| Area | Requirement | Classification | Evidence |
| :--- | :--- | :--- | :--- |
| Persistent Catalogue | SQLite FTS5 store behind `CatalogueStore` trait | **ALREADY SATISFIED** | `crates/skill-discovery/src/sqlite_store.rs` |
| Persistent Catalogue | Idempotent sync, schema versioning, WAL/corruption/migration tests | **ALREADY SATISFIED** | `skill_discovery` (`8/8`), `cli_integration` (`12/12`) |
| Neural Retrieval | Optional ONNX (`--features onnx`), `ort = "2.0.0-rc.10"`, BM25 fallback | **ALREADY SATISFIED** | `skill_ranking` (`29/29`), `linux-strict-offline-onnx` CI |
| Benchmarking | Reproducible 1k, 10k, and 100k BM25 + SQLite FTS5 benchmark reports | **COMPLETE** | `benchmarks/v0.4/reports/v0.3-baseline.json`, `v0.4-sqlite-fts5.json` |
| Deferred UI | Interactive TUI | **REJECT / DEFER** | Out of scope (`CLI-first`) |
