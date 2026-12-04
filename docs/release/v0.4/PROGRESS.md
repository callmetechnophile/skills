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

## Iteration 2 — Milestone 1 (SQLite Catalogue Infrastructure)
- **Task ID:** `M1-SQLITE`
- **Objective:** Implement `CatalogueStore` & `IndexBuilder` traits in `skill-registry` and `SqliteCatalogueStore` in `skill-discovery` using `rusqlite` (`0.32`, `bundled`).
- **Files Modified:**
  - `Cargo.toml`
  - `crates/skill-discovery/Cargo.toml`
  - `crates/skill-registry/src/catalogue_store.rs`
  - `crates/skill-registry/src/lib.rs`
  - `crates/skill-discovery/src/sqlite_store.rs`
  - `crates/skill-discovery/src/lib.rs`
  - `docs/release/v0.4/DECISIONS.md`
- **Implementation Summary:** Implemented normalized SQLite schema (`skills`, `repositories`, `skill_tags`, `catalogue_metadata`, `sync_checkpoints`, `index_metadata`, `skills_fts` FTS5, `skill_embeddings`), WAL mode, 5000ms busy timeout, `TransactionBehavior::Immediate`, parameterized SQL, corruption/schema-version checks, and JSON index import/export.
- **Tests Executed:** `cargo +stable-x86_64-pc-windows-gnu test -p skill-registry -p skill-discovery`
- **Test Results:** PASS (6/6 in `skill-discovery`, 3/3 in `skill-registry`).
- **Remaining Defects:** 100k SQLite scale benchmark and multi-process CLI concurrency test to be run in M3/M4.
- **Next Task:** `M2-ONNX` — Evaluate candidate embedding models and implement `EmbeddingProvider` + optional `onnx` Cargo feature in `skill-ranking`.

## Iteration 3 — Milestone 2 (ONNX Local Neural Embeddings)
- **Task ID:** `M2-ONNX`
- **Objective:** Evaluate candidate models and implement `EmbeddingProvider`, `ModelManager`, `WordPieceTokenizer`, optional `OnnxEmbeddingProvider` (`--features onnx`), and `HybridRetrievalBackend` with deterministic BM25 fallback.
- **Files Modified:**
  - `crates/skill-ranking/Cargo.toml`
  - `crates/skill-ranking/src/embedding_provider.rs`
  - `crates/skill-ranking/src/retrieval_backend.rs`
  - `crates/skill-ranking/src/lib.rs`
  - `docs/release/v0.4/DECISIONS.md`
- **Implementation Summary:** Selected `sentence-transformers/all-MiniLM-L6-v2` (384-dim, Apache-2.0) in `ADR-003`. Implemented `ModelManager` (explicit local install + SHA-256 verification), `WordPieceTokenizer` (`MAX_SEQ_LEN=256`, `MAX_INPUT_BYTES=16KB`), `OnnxEmbeddingProvider` (`ort 2.0.0-rc.15` `load-dynamic` CPU), `validate_and_normalize_embedding` (NaN/Inf rejection), and `HybridRetrievalBackend` with automatic BM25 fallback.
- **Tests Executed:** `cargo +stable-x86_64-pc-windows-gnu test -p skill-ranking --features onnx` and `cargo +stable-x86_64-pc-windows-gnu clippy -p skill-ranking --all-targets --features onnx -- -D warnings`.
- **Test Results:** PASS (4/4 tests, 0 clippy warnings).
- **Remaining Defects:** Live `.onnx` model inference against an external `onnxruntime` shared library is opt-in and requires user-installed model/runtime artifacts.
- **Next Task:** `M3-HYBRID` — Wire SQLite FTS5 candidate generation + bounded `HybridRetrievalBackend` reranking in `router-core`, and benchmark 1k/10k/100k SQLite + FTS5 scale.

## Iteration 4 — Milestone 3 (Hybrid Search & Index Optimization)
- **Task ID:** `M3-HYBRID`
- **Objective:** Integrate SQLite FTS5 bounded candidate generation + `HybridRetrievalBackend` reranking into `router-core` and optimize 100k ingestion/search.
- **Files Modified:**
  - `crates/router-core/Cargo.toml`
  - `crates/router-core/src/lib.rs`
  - `crates/skill-discovery/src/sqlite_store.rs`
  - `crates/router-core/benches/v04_sqlite_benchmarks.rs`
  - `benchmarks/v0.4/reports/v0.4-sqlite-fts5.json`
- **Implementation Summary:** Added `SkillRouter::search_catalogue`, `EnterpriseSearchOptions`, `EnterpriseSearchResult`, `onnx` feature propagation, $O(\log N)$ `rowid`-indexed FTS5 updates with `prepare_cached`, and single-query tag aggregation.
- **Tests Executed:** `cargo test -p skill-discovery`, `cargo bench -p router-core --bench v04_sqlite_benchmarks`.
- **Test Results:** PASS (100k SQLite ingest `16.36s` (`6114 rec/s`), DB `77.18MB`, FTS5+hybrid search `P50=6.19ms` / `P95=284.94ms`, `MRR@10=1.000`).
- **Remaining Defects:** None.
- **Next Task:** `M4-CLI` — Extend `skill-router` CLI (`index`, `search`, `catalog-stats`, `model-info`, `model-verify`, `model-install`) with integration & multi-process tests.

## Iteration 5 — Milestone 4 (CLI Integration & Multi-Process Concurrency)
- **Task ID:** `M4-CLI`
- **Objective:** Extend `skill-router` with `index`, `search`, `catalog-stats`, `model-info`, `model-verify`, `model-install`, and `sync-catalog --db`, plus integration and multi-process WAL tests.
- **Files Modified:**
  - `crates/router-cli/Cargo.toml`
  - `crates/router-cli/src/main.rs`
  - `crates/router-cli/tests/cli_integration.rs`
- **Implementation Summary:** Wired all V0.4 SQLite and ONNX model commands into `router-cli` with `--json`, `--no-network`, `--db`, `--model-path`, and non-zero error exit codes.
- **Tests Executed:** `cargo +stable-x86_64-pc-windows-gnu test -p router-cli`
- **Test Results:** PASS (5/5 `cli_integration` tests passed, including 4-process concurrent SQLite WAL test).
- **Remaining Defects:** None.
- **Next Task:** `M5-SEC` — Security & reliability regression audit (SQL injection, path traversal, model checksum/bounds, trust policy preservation).

## Iteration 6 — Milestone 5 (Security & Reliability) & Milestone 6 (TUI Deferral)
- **Task ID:** `M5-SEC`, `M6-TUI`
- **Objective:** Add SQLite/ONNX security regression tests and evaluate optional TUI (`ratatui`).
- **Files Modified:**
  - `crates/skill-discovery/src/sqlite_store.rs`
  - `crates/skill-ranking/src/embedding_provider.rs`
  - `docs/release/v0.4/DECISIONS.md`
  - `docs/release/v0.4/ACCEPTANCE_CRITERIA.md`
- **Implementation Summary:** Added `test_sqlite_security_injection_traversal_and_trust_preservation` and `test_model_manifest_rejects_unsafe_metadata`; documented `ADR-004` deferring optional `ratatui` TUI (`V0.4-AC-07` = `DEFERRED`).
- **Tests Executed:** Workspace tests & clippy in next step.
- **Test Results:** Pending full M7 validation.
- **Remaining Defects:** None.
- **Next Task:** `M7-CI-DOCS` — Update CI workflow (`.github/workflows/test.yml`), `README.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/releases/V0.4_ACCEPTANCE_CRITERIA.md`, run all gates, commit, push, and verify cross-platform CI.

## Iteration 7 — Milestone 7 (CI, Documentation & Final Verification)
- **Task ID:** `M7-CI-DOCS`
- **Objective:** Update CI workflow (`.github/workflows/test.yml`), `README.md`, `CHANGELOG.md`, `docs/releases/V0.4_ACCEPTANCE_CRITERIA.md`, run all local V0.3+V0.4 gates, and push to `origin feat/v0.4-enterprise-local-models`.
- **Files Modified:**
  - `.github/workflows/test.yml`
  - `README.md`
  - `CHANGELOG.md`
  - `crates/router-core/src/lib.rs`
  - `docs/releases/V0.4_ACCEPTANCE_CRITERIA.md`
  - `docs/release/v0.4/ACCEPTANCE_CRITERIA.md`
  - `docs/release/v0.4/PROGRESS.md`
- **Tests Executed:** `fmt --check`, `check --workspace`, `test --workspace` (56 tests), `test -p skill-ranking --features onnx` (5 tests), `check -p router-cli --features onnx`, `clippy -D warnings`, `build --release -p router-cli`, `npm run test:legacy-archive` (33/33), `parity-harness.mjs` (7/7), `router_benchmarks --enforce-thresholds`.
- **Test Results:** PASS (all local gates green).
- **Remaining Defects:** None.
- **Next Task:** Watch GitHub Actions CI on `origin feat/v0.4-enterprise-local-models` and deliver final V0.4 report.

## Iteration 8 — Live ONNX Inference Verification (`all-MiniLM-L6-v2`)
- **Task ID:** `M2-LIVE-ONNX`
- **Objective:** Close the V0.4 ONNX live-inference verification gap using a real locally installed `sentence-transformers/all-MiniLM-L6-v2` model on CPU.
- **Files Modified:**
  - `.gitignore`
  - `crates/skill-ranking/src/embedding_provider.rs`
  - `crates/router-core/src/lib.rs`
  - `crates/router-core/Cargo.toml`
  - `crates/router-core/benches/v04_onnx_live_eval.rs`
  - `benchmarks/v0.4/real_queries.json`
  - `.github/workflows/test.yml`
  - `README.md`
  - `docs/release/v0.4/ACCEPTANCE_CRITERIA.md`
  - `docs/releases/V0.4_ACCEPTANCE_CRITERIA.md`
  - `docs/release/v0.4/DECISIONS.md`
  - `docs/release/v0.4/evidence/onnx-live-verification.json`
  - `docs/release/v0.4/evidence/onnx-live-verification.md`
- **Implementation Summary:** Strictly validated ONNX output tensor shapes in `OnnxEmbeddingProvider::embed_batch`, persisted lazy candidate embeddings in `SkillRouter::search_catalogue`, added failure-handling unit tests + live corrupt-ONNX test, built `v04_onnx_live_eval` benchmark + `benchmarks/v0.4/real_queries.json`, and added optional `workflow_dispatch` `onnx-live-eval` CI job.
- **Tests Executed:** `v04_onnx_live_eval --enforce-live` (synthetic `eval`/`tune` + `3,242` real repo skills), `skill-ranking --features onnx` (7 unit + 1 ignored live-ORT), `skill-router search --neural --no-network`, and full workspace/CI gates.
- **Test Results:** PASS (`real-repo:3242` `neural_only`: `MRR@10=0.833`, `Rec@10=0.847`, `nDCG@10=0.771`, `P95=136.25ms` vs `bm25`: `MRR@10=0.623`, `Rec@10=0.611`, `nDCG@10=0.505`).
- **Remaining Defects:** None.


## Iteration 9 — Release Hardening & Retrieval Validation
- **Task ID:** `V0.4-HARDEN`
- **Objective:** Reconcile model provenance, prove offline ONNX determinism & missing-ORT safety, diagnose & fix hybrid retrieval degradation, expand real-repo relevance dataset to 64 queries (`42` tune / `22` eval), and audit benchmark methodology.
- **Files Modified:**
  - `crates/skill-ranking/src/embedding_provider.rs`
  - `crates/skill-ranking/src/retrieval_backend.rs`
  - `crates/router-core/src/lib.rs`
  - `crates/router-cli/src/main.rs`
  - `crates/router-cli/tests/offline_onnx_integration.rs`
  - `crates/router-core/benches/v04_onnx_live_eval.rs`
  - `crates/router-core/benches/v04_sqlite_benchmarks.rs`
  - `benchmarks/v0.4/real_queries.json`
  - `docs/release/v0.4/DECISIONS.md`
  - `docs/release/v0.4/ACCEPTANCE_CRITERIA.md`
  - `docs/releases/V0.4_ACCEPTANCE_CRITERIA.md`
  - `docs/release/v0.4/evidence/onnx-live-verification.json`
  - `docs/release/v0.4/evidence/onnx-live-verification.md`
- **Implementation Summary:** Replaced `"local"` revision with verified `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, added `vocab_sha256`/byte-size/pooling/revision validation and atomic staged `install_from_local`, caught `ort::init()` panic on missing `ORT_DYLIB_PATH`, added `HybridCalibrated` & `HybridRrf` fusion modes (`calibrated_w065` improved `eval` `MRR@10` from `0.410` to `0.607`), and expanded `real_queries.json` to `64` validated queries (`b9608d79`).
- **Tests Executed:** Full workspace suite, `skill-ranking --features onnx`, `offline_onnx_integration` (normal + `--ignored`), `v04_onnx_live_eval --enforce-live`, `clippy -D warnings`, legacy archive (`33/33`), and parity harness (`7/7`).
- **Test Results:** PASS.
- **Remaining Defects:** Linux `unshare -r -n` network-namespace test not executed on Windows host (offline isolation enforced via `--no-network` + `HF_HUB_OFFLINE=1`/`TRANSFORMERS_OFFLINE=1`/`NO_PROXY=*`); `V0.4-AC-07` (TUI) remains `DEFERRED`.


## Iteration 10 — Final Release Hardening
- **Task ID:** `V0.4-RC-HARDEN`
- **Objective:** Add OS-level network-namespace offline ONNX CI job on Linux (`ubuntu-latest`), set `neural-only` (`neural_weight = 1.0`) as the selected ranking strategy when neural search is enabled (`use_neural: false` by default), verify 64-query dataset integrity, and profile ONNX RSS/cold/warm/throughput metrics.
- **Files Modified:**
  - `.github/workflows/test.yml`
  - `crates/router-core/src/lib.rs`
  - `crates/skill-ranking/src/retrieval_backend.rs`
  - `crates/router-cli/tests/offline_onnx_integration.rs`
  - `crates/router-core/benches/v04_onnx_live_eval.rs`
  - `docs/release/v0.4/DECISIONS.md`
  - `docs/release/v0.4/evidence/onnx-live-verification.json`
  - `docs/release/v0.4/evidence/onnx-live-verification.md`
  - `docs/release/v0.4/PROGRESS.md`
- **Local Verification Results (Windows x86_64):** PASS (`cargo fmt --check`, `check --workspace`, `test --workspace`, `skill-ranking --features onnx` 8/8 + 1 ignored, `offline_onnx_integration` 1/1 + 1/1 `--ignored`, `clippy -D warnings`, `release` build, `npm run test:legacy-archive` 33/33, `parity-harness.mjs` 7/7). Windows local offline tests used `--no-network` + env guards and did not establish OS-level network isolation.
- **GitHub Actions CI Results (Run `47283798727`, HEAD `6743f823689f317ab0d79fb49f6807b843ad5cdd`):**
  - `Linux Strict Network-Isolated Offline ONNX Test` (Job `144876733993`, <https://github.com/callmetechnophile/skills/actions/runs/47283798727/job/144876733993>): **PASS** (`unshare -r -n` with `ip netns` fallback, network unavailability verified before tests).
  - `Rust Core CI` (`ubuntu-latest` `144875480130`, `macos-latest` `144875480342`, `windows-latest` `144875480522`), `Rust Performance Benchmarks (RUST-AC-17)` (`144876734063`), and `Legacy V0.2 Reference Archive & Catalog Check` (`Node 20` `144875479916`, `Node 22` `144875480706`): **PASS**.
  - `Optional Live ONNX Model Verification` (`144875482828`, `workflow_dispatch`-only): **SKIPPED**.


## Final Verification Record — CI Run #56
- **Verified HEAD:** `2d2bd34b32f570efaedc1ba1a3f6b2372f628f19` (`feat/v0.4-enterprise-local-models`)
- **CI Run #56:** `47288272029` (<https://github.com/callmetechnophile/skills/actions/runs/47288272029>, `pull_request` event on PR #4)
- **Job Results:**
  - `Rust Core CI (ubuntu-latest)` (`144890170689`): **PASS**
  - `Rust Core CI (macos-latest)` (`144890170548`): **PASS**
  - `Rust Core CI (windows-latest)` (`144890170268`): **PASS**
  - `Legacy V0.2 Reference Archive & Catalog Check (Node 20)` (`144890170566`): **PASS**
  - `Legacy V0.2 Reference Archive & Catalog Check (Node 22)` (`144890170625`): **PASS**
  - `Rust Performance Benchmarks (RUST-AC-17)` (`144891192275`): **PASS**
  - `Linux Strict Network-Isolated Offline ONNX Test` (`144891192228`, <https://github.com/callmetechnophile/skills/actions/runs/47288272029/job/144891192228>): **PASS**
  - `Optional Live ONNX Model Verification` (`144890172561`, `workflow_dispatch`-only): **SKIPPED**
