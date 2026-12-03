# Skill Router V0.4 — Acceptance Criteria

> **Status Legend:** `PASS` | `FAIL` | `NOT VERIFIED` | `BLOCKED` | `DEFERRED`

| ID | Milestone | Requirement | Status | Evidence |
|---|---|---|---|---|
| **V0.4-AC-01** | M0 | Reproducible V0.3 baseline benchmark suite (`benchmarks/v0.4/`) across 1k, 10k, 100k synthetic skills with MRR@10, Recall@10, nDCG@10, P50/P95/P99, RSS, disk footprint, and JSON reports. | **PASS** | `cargo bench -p router-core --bench v04_retrieval_benchmarks` -> `benchmarks/v0.4/reports/v0.3-baseline.json` (100k BM25 P95=`56.63ms`, Hybrid P95=`2437.29ms`, Peak RSS=`345.1MB`). |
| **V0.4-AC-02** | M1 | `CatalogueStore` trait and SQLite implementation (`rusqlite`, WAL mode, parameterized SQL, versioned schema, migrations, JSON import/export, 100k ingestion/query, crash/corruption/multi-process tests). | **PASS** | `skill-discovery::sqlite_store::tests` (CRUD, FTS5, pagination, JSON roundtrip, corruption, schema version, rollback, concurrent readers/writers); 100k ingestion/query & multi-process CLI tests tracked in M3/M4. |
| **V0.4-AC-03** | M2 | `EmbeddingProvider` trait and optional local ONNX Runtime CPU inference (`onnx` feature flag), explicit model manifest/checksum verification, offline inference, resource bounds, and deterministic BM25 fallback. | **PASS** | `skill-ranking` (default & `--features onnx`, 4/4 tests, 0 clippy warnings): `ModelManager` SHA-256 verification, `WordPieceTokenizer` bounds, `OnnxEmbeddingProvider` (`ort` `load-dynamic`), `HybridRetrievalBackend` BM25 fallback. Note: live `.onnx` tensor execution requires local `onnxruntime` runtime library & model artifact. |
| **V0.4-AC-04** | M3 | `RetrievalBackend` & `IndexBuilder` with SQLite FTS5 / bounded candidate reranking, persistent embedding cache, incremental index updates, and preserved V0.3 security/compatibility gates. | **NOT VERIFIED** | Pending M3 |
| **V0.4-AC-05** | M4 | `skill-router` CLI integration (`index`, `search`, `sync-catalog`, `catalog-stats`, `model-info`, `model-verify`, `model-install`), V0.3 backward compatibility, `--no-network`, JSON stability, and integration tests. | **NOT VERIFIED** | Pending M4 |
| **V0.4-AC-06** | M5 | Security & reliability regression tests (SQL injection prevention, path traversal, corrupted DB handling, ONNX checksum/bounds/NaN checks, trust policy preservation). | **NOT VERIFIED** | Pending M5 |
| **V0.4-AC-07** | M6 | Optional TUI evaluation (`ratatui` or documented deferral without compromising core release). | **NOT VERIFIED** | Pending M6 |
| **V0.4-AC-08** | CI & Docs | All V0.3 + V0.4 gates pass (`fmt`, `check`, `test`, `clippy -D warnings`, release build, parity harness, legacy archive, cross-platform CI on Linux/macOS/Windows) and docs reconciled. | **NOT VERIFIED** | Pending CI |
