# Issue #3 — V0.4 Enterprise-Scale Catalogue & Neural Retrieval Status (Agent B)

**Issue:** `#3` (`OPEN`) — `V0.4: enterprise-scale local catalogue and neural retrieval`  
**Decision:** Keep Issue `#3` **OPEN** (do not close prematurely without committed 100k benchmark evidence).

## Requirement Classification
| Area | Requirement | Classification | Evidence |
| :--- | :--- | :--- | :--- |
| Persistent Catalogue | SQLite FTS5 store behind `CatalogueStore` trait | **ALREADY SATISFIED** | `crates/skill-discovery/src/sqlite_store.rs`, `crates/skill-registry/src/catalogue_store.rs` |
| Persistent Catalogue | Idempotent sync, schema versioning, WAL/corruption/migration tests | **ALREADY SATISFIED** | `skill_discovery` (`8/8` tests), `cli_integration` (`12/12` tests) |
| Neural Retrieval | Optional ONNX (`--features onnx`), `ort = "2.0.0-rc.10"`, BM25 fallback | **ALREADY SATISFIED** | `crates/skill-ranking/src/embedding_provider.rs`, `retrieval_backend.rs` (`29/29` tests) |
| Neural Retrieval | Offline inference, pinned SHA-256/revision/license, no silent downloads | **ALREADY SATISFIED** | `offline_onnx_integration.rs`, `.github/workflows/test.yml` (`linux-strict-offline-onnx`) |
| Benchmarking | 10k-skill benchmark & V0.6 confidence evaluation | **ALREADY SATISFIED** | `crates/router-core/benches/router_benchmarks.rs`, `v06_confidence_eval.rs` |
| Benchmarking | 100k-skill committed benchmark report (latency/RSS/index time) | **DEFER** | 100k workloads exist in `v04_retrieval_benchmarks.rs` & `v04_sqlite_benchmarks.rs`, but no committed 100k report |
| Deferred UI | Interactive TUI | **REJECT / DEFER** | Explicitly out of scope for stabilization (`CLI-first`) |
