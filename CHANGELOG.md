# Changelog

All notable changes to this project are documented in this file.

## [1.0.0-rc.1] - 2026-12-06 (release/v1-candidate)

> **Release Status:** V1 release candidate. All internal engineering, security, lifecycle, embedding-cache, SQLite, retrieval calibration, CLI, and CI quality gates pass. `V0.5-AC-08` independent external human review remains **DEFERRED**.

### Added & Fixed
- **Crates.io Packaging & Dual-Native Distribution (`skill-router`, `skill-router-*`, `node/`, `spec/`):** Prepared `skill-router` (CLI + `skill_router` Rust library facade) and 12 `skill-router-*` internal crates in topological order (`docs/release/CRATES_IO_ARCHITECTURE.md`), added unified `skill-router.config.json` & non-shell `launch --authorize`, added standalone native TypeScript/Node.js distribution (`automatic-agent-skill-router`), and added manual `.github/workflows/publish-crates.yml`.
- **V0.6 Absolute Retrieval Confidence & Abstention (`skill-ranking`, `router-core`, `router-cli`):** Replaced per-query min-max normalization and provenance floors with absolute lexical (`idf_coverage` + saturated BM25) + raw cosine semantic confidence (`ConfidenceBand`), rank-1 candidate abstention gate (`top_confidence < 0.42`), and full-corpus offline ONNX evaluation (`100%` negative abstention, `0%` positive false abstention).
- **Security & Lifecycle Hardening (`skill-security`, `skill-lifecycle`, `router-core`):** Fixed fork-bomb regex (`SEC-DESTRUCT-001`), URL-order exfiltration (`SEC-EXFIL-001`), false positives on API auth headers, `scan_with_commit` SHA preservation, supporting-file scanning & monotonic ledger trust escalation in `route()`, `validate_ancestor_containment` in `install_skill_impl` / `TxOperation::Install` recovery, and Windows reserved-name validation.
- **Embedding Cache & SQLite Integrity (`skill-discovery`, `router-core`):** Keyed `skill_embeddings` by `model_id@model_revision`, rejected non-finite/dimension-mismatched/empty-SHA cache entries, updated `doc_count` on single-record mutations, enabled Unicode/1-char FTS5 queries, and failed closed on malformed `supported_agents_json`.
- **CLI & Env Fixes (`router-cli`, `skill-ranking`):** `ModelManager::default_model_dir` now honors `SKILL_ROUTER_MODEL_DIR`; fixed global `--agent`/`--workflow` shadowing; propagated errors in `sync-catalog --db` and missing `--import-json`; added `ARCHITECTURE.md`, `CONTRIBUTING.md`, and `.env.example`.

## [0.5.0-untagged] - 2026-12-06 (PR #6 `e29d41b8`, PR #7 `7e6c8cd9`)

> **Release Status:** Engineering milestones M0–M3 and post-merge dangling-symlink hardening are merged on `main`, but **`v0.5.0` remains untagged** pending independent human annotation (`V0.5-AC-08: NOT VERIFIED`).

### Added
- **Cross-Process Lifecycle Locking & Crash Recovery (`skill-lifecycle`):** Added `fd-lock` advisory locking (`<ledger>.lock`, 10 s bounded timeout), Stage 8 TOCTOU re-validation, `.skill-router-tx.json` (`Prepared` / `Committed` / `RolledBack`) intent recovery, `path_exists_no_follow` / `remove_path_any` dangling-symlink & Windows directory-symlink handling, and multi-process / child-`kill()` / symlink rollback regression tests.
- **Bounded Cold ONNX Indexing (`skill-ranking`, `router-core`):** Added dynamic per-batch `seq_len` padding, `DEFAULT_INDEX_BATCH_SIZE = 16`, and streaming SQLite embedding upserts (`m2-cold-onnx-bounded.json`: `173.21 MB` peak RSS, `-84.5%` vs `1,114.54 MB` M0 baseline; `43.91 texts/s`; `73.83 s` combined cold embedding + SQLite persistence).
- **Expanded Evaluation & Blinded Annotation Package (`benchmarks/v0.5/`):** Added `real_queries_v3.json` (`96` queries: `60` `tune`, `36` held-out `eval`, `SHA-256: 57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`), `review_protocol.md`, `v05_retrieval_eval`, and `benchmarks/v0.5/annotation_package/` (`v1.3.0`: `ANNOTATOR_INSTRUCTIONS.md`, `build_annotation_package.py`, `score_annotations.py` with both two-reviewer `V0.5-AC-08` mode and `--mode single` provisional evaluation producing `single-reviewer-provisional` while hard-blocking `human-audited-v3`, `reviewer/blinded_candidates.json`, `reviewer/reviewer_a_template.csv`, `reviewer/reviewer_b_template.csv`, `reviewer/single_reviewer_template.csv`).

### Fixed
- **Post-Merge Dangling-Symlink Rollback (`skill-lifecycle`, PR #7 `7e6c8cd9`):** Replaced `.exists()` / `.is_dir()` checks in rollback, backup restoration, and verification with `path_exists_no_follow` and `remove_path_any`, propagating non-`NotFound` I/O errors and adding cross-platform symlink rollback/recovery regression tests.

### Deferred (V0.6)
- **Absolute Retrieval Confidence & Out-of-Domain Abstention (Issue #8):** Tracked for V0.6 because per-query min-max normalization in `HybridCalibrated` assigns `0.7525–0.9473` `top1_score` to out-of-domain negative queries.
- **Independent Blinded Human Annotation (`V0.5-AC-08`):** Remains **`NOT VERIFIED`** until `>= 2` external human reviewers complete `benchmarks/v0.5/annotation_package/`.

## [0.4.0] - 2026-12-03 (feat/v0.4-enterprise-local-models)

### Added
- **Reproducible 1k/10k/100k Benchmarks (`benchmarks/v0.4/`):** Added `v04_retrieval_benchmarks` and `v04_sqlite_benchmarks` measuring `MRR@10`, `Recall@10`, `nDCG@10`, `P50`/`P95`/`P99` latency, ingestion throughput, Peak RSS, and disk footprint (`benchmarks/v0.4/reports/v0.3-baseline.json` and `v0.4-sqlite-fts5.json`).
- **SQLite Catalogue Storage (`skill-registry`, `skill-discovery`):** Added `CatalogueStore` & `IndexBuilder` traits and `SqliteCatalogueStore` (`rusqlite` `0.32` `bundled`, WAL mode, `5000ms` busy timeout, parameterized SQL, FTS5 `rowid`-indexed updates, versioned schema, corruption/schema-version checks, JSON import/export, sync checkpoints, and `skill_embeddings` table).
- **Optional Local ONNX Embeddings (`skill-ranking`, `router-core`, `router-cli`):** Added `EmbeddingProvider`, `ModelManager` (explicit local install + SHA-256 verification), `WordPieceTokenizer` (`MAX_SEQ_LEN=256`, `MAX_INPUT_BYTES=16KB`), `OnnxEmbeddingProvider` behind `--features onnx` (`ort 2.0.0-rc.10` `load-dynamic` CPU), and `HybridRetrievalBackend` with deterministic BM25 fallback.
- **Enterprise CLI Commands (`router-cli`):** Added `index`, `search`, `catalog-stats`, `model-info`, `model-verify`, `model-install`, and `sync-catalog --db`, plus 4-process concurrent SQLite WAL integration tests.

### Deferred
- **Optional `ratatui` TUI (`OPT-03` / `V0.4-AC-07`):** Documented deferral in `docs/release/v0.4/DECISIONS.md` (`ADR-004`).

## [0.3.3] - 2026-11-29 (feat/rust-core-v0.3)

### Added
- **Cross-Engine Differential Parity Harness (`RUST-AC-16`):** Added `scripts/parity-harness.mjs` validating JSON-schema and behavioral parity between Node.js V0.2 and Rust `skill-router` across all 7 canonical E2E scenarios (`7/7 PASSED`), generating `docs/release/v0.3/evidence/ac-16-parity-report.json` and `.md`.
- **Performance Benchmark Suite (`RUST-AC-17`):** Added `crates/router-core/benches/router_benchmarks.rs` (`harness = false`) with `--enforce-thresholds`, verifying cold-start (`P50 = 0.0791 ms`, `P95 = 0.1440 ms`, `P99 = 0.2986 ms < 20.0 ms`) and 10,000-skill BM25 search (`P50 = 3.6739 ms`, `P95 = 8.0903 ms`, `P99 = 13.6773 ms < 50.0 ms`), generating `docs/release/v0.3/evidence/ac-17-benchmark-report.json` and `.md`.
- **CI Gates (`.github/workflows/test.yml`):** Added `RUST-AC-16` parity harness execution to `rust-ci` (Ubuntu, macOS, Windows), added `rust-bench` job enforcing `RUST-AC-17` thresholds on `ubuntu-latest`, and replaced active V0.2 syntax checks with `legacy-archive-check`.

### Fixed & Reconciled (Pre-Merge Remediation)
- **Branch Reconciliation:** Merged `origin/main` (`2206a48`) into `feat/rust-core-v0.3`, resolving `.github/workflows/test.yml` and preserving `skills/community/` and `catalog/skillsdirectory-index.json`.
- **Registry Error Propagation (`skill-discovery`, `router-core`, `router-cli`):** Replaced silent `if let Ok(...)` / `unwrap_or_default()` suppression in `InstalledRegistry::search`, `SkillsDirectoryRegistry::search`, `SkillRouter::find`, and `SkillRouter::route` with explicit `RouterError::Registry` propagation (`test_corrupted_registry_returns_error_instead_of_empty_results`).
- **Catalog Schema Compatibility (`skill-discovery`):** Added `#[serde(alias = "fetchedAt")]` and `#[serde(alias = "nextOffset")]` (plus `#[serde(default)]`) to `SkillsDirectoryIndex` so `catalog/skillsdirectory-index.json` deserializes cleanly.
- **Local Registry Scan & Metadata Alignment:** Pruned `LocalRegistry::scan_dir` recursion once `SKILL.md` is found in a skill directory, aligned `router-cli` banner/about strings to `V0.3`, and updated `AGENTS.md` to reference `skill-router` instead of retired V0.2 `npm run` scripts.
- **Performance Optimizations:** Added lazy `OnceLock<reqwest::Client>` initialization in `skill-discovery` and `skill-lifecycle`, static `OnceLock` regex rules in `skill-security::TrustScanner`, and zero-allocation `LexicalMatcher::compute_bm25_scores` with a precomputed token byte lookup table in `skill-ranking`.
- **Discovery & CLI Testability:** Added `SKILL_ROUTER_GITHUB_API_BASE` environment override support in `skill-discovery::DirectoryResolver` and `router-cli` `install-skill`.
- **Node.js V0.2 Retirement (`RUST-AC-19`):** Retired the active Node.js V0.2 runtime (`src/` and legacy `scripts/*.mjs`) and archived it under `tests/legacy-v0.2-reference/` as a test-only parity oracle; updated `package.json` to `0.3.0` and `README.md` to document `skill-router` as the sole production runtime.

## [0.3.2.5] - 2026-11-29 (feat/rust-core-v0.3)

### Documentation
- Reconciled `docs/releases/V0.3_ACCEPTANCE_CRITERIA.md` and PR #2 metadata with verified CI evidence (`46187591429` on `9e96d7951e763349292a0bb4c0440c760fc34d03`), preserving `NOT VERIFIED` on `RUST-AC-16`/`RUST-AC-17`, `DEFERRED` on `RUST-AC-19` and `OPT-01`–`OPT-03`, and all documented concurrency/crash-consistency limitations.

## [0.3.2.4] - 2026-11-29 (feat/rust-core-v0.3)

### Changed
- **Production Installation API Isolation (`skill-lifecycle` & `router-core`):** Removed `tree_fixture`, `content_fixture`, `files_fixture`, and `commit_sha_fixture` from public `InstallOptions`. Moved all fixture injection into `#[cfg(test)]`-only `TestInstallHooks` and `install_skill_with_hooks()`, ensuring production builds always execute upstream HTTP retrieval with zero fixture bypasses.
- **Tests:** Updated `router-core` and `skill-lifecycle` tests and added `test_production_install_path_uses_upstream_http_retrieval` and `test_invalid_commit_sha_fixture_rejected`.

## [0.3.2.3] - 2026-11-29 (feat/rust-core-v0.3)

### Changed
- **Production API Isolation (`skill-lifecycle`):** Removed `ConcurrentLedgerHook`, `FailStage`, `InstallOptions.concurrent_hook`, and `InstallOptions.fail_stage` from the public production API. Moved all fault-injection and concurrent ledger mutation hooks into `#[cfg(test)]`-only `TestInstallHooks` and `install_skill_with_hooks()`.
- **Documentation (`V0.3_ACCEPTANCE_CRITERIA.md`):** Documented the ledger read/validate/write race window, absence of cross-process advisory locking, and distinction between simulated interleaving tests and multi-process testing.

## [0.3.2.2] - 2026-11-29 (feat/rust-core-v0.3)

### Fixed
- **Concurrent Ledger Integrity (`skill-lifecycle`):** Hardened `commit_verified_ledger_record()` to reject concurrent ledger entry creation during a first installation and concurrent ledger entry deletion during an update, triggering filesystem rollback instead of silently overwriting or recreating records.
- **Regression Tests:** Added `test_v0322_concurrent_ledger_integrity_and_rollback` verifying concurrent creation, hash mutation (including under `--force`), and deletion with full filesystem and ledger state assertions.
- **Acceptance Criteria:** Reconciled `docs/releases/V0.3_ACCEPTANCE_CRITERIA.md` with GitHub Actions run `46180380298` (`6abf6aba151711f0c8224e055d95d908f3667865`) and separated automated test evidence from manual review notes.

## [0.3.2.1] - 2026-11-29 (feat/rust-core-v0.3)

### Fixed
- **Installation Update Transaction (`skill-lifecycle`):** Fixed bug where updating an intact installed skill to a new commit without `--force` failed during ledger commit because `record_installation()` re-compared the newly replaced destination directory against the previous ledger hash. Added `commit_verified_ledger_record()` which validates concurrent ledger consistency against the pre-replacement hash.
- **Fail-Closed Integrity Verification (`skill-lifecycle`):** Replaced `if let Ok(...)` in `record_installation()` with explicit `Result` propagation (`LifecycleError::TamperDetected`) and blocked recording `REJECTED` / `QUARANTINED` trust states even under `--force`.
- **Regression Tests:** Added `test_v0321_update_intact_reinstall_untracked_and_fail_closed_matrix` covering all 10 transaction, overwrite, fail-closed, rollback, and temp-dir cleanup invariants.

## [0.3.2] - 2026-11-29 (feat/rust-core-v0.3)

### Security & Reliability
- **Upstream Commit Resolution (`skill-lifecycle`):** Removed `"main"` fallback in `resolve_head_commit_sha()`. Validated 40/64-char hex commit SHAs, distinguished HTTP 404, 401/403, 429, timeouts, malformed JSON, and invalid SHAs. `check_for_updates()` now reports `UNKNOWN` on upstream failures and never marks unavailable upstreams as `UP_TO_DATE`.
- **Complete Skill Directory Installation (`skill-lifecycle` & `skill-registry`):** Replaced single-file `SKILL.md` installation with full skill directory installation at pinned commit SHAs, including nested subdirectories (`scripts/`, `references/`, `assets/`), strict path validation (rejecting traversal, absolute paths, drive prefixes, backslashes, symlinks, duplicate normalized paths, and unscannable binary extensions), configurable file/total size and file count limits, multi-file `TrustScanner` inspection, and canonical length-prefixed directory SHA-256 hashing (`compute_directory_sha256`, `compute_entries_sha256`).
- **Transactional Consistency & Rollback (`skill-lifecycle`):** Implemented unique staging directory verification, backup-and-restore directory replacement, and filesystem rollback if ledger commit fails. Removed fabricated `"1.0.0"` and `"Reviewed upstream license"` defaults in favor of parsed frontmatter or `"UNSPECIFIED"`.
- **Tree Truncation & Catalog Hardening (`skill-discovery`):** Enforced `GitTreeResponse.truncated` (`TREE_TRUNCATED` error; never caches truncated trees), added rate-limit/auth error differentiation, rejected `limit == 0` and `limit > MAX_SYNC_LIMIT`, validated catalog JSON schemas, and preserved existing valid catalog indexes on sync failure.
- **Trust & Integrity Enforcement (`skill-activation`, `router-core`, `skill-discovery`):** Verified complete installed directory hashes in `InstalledRegistry::retrieve_content()` before activation and added negative tests for `UNSCANNED` and `SCANNING` states.
- **CLI Correctness (`router-cli`):** Renamed `update-skills` to `check-updates` (preserving `update-skills` / `update:skills` as deprecated check-only aliases), removed unused `--force`, added `--root` and `--dry-run`, honored `--no-network` across lifecycle commands, and added binary integration tests (`crates/router-cli/tests/cli_integration.rs`).

## [0.3.1] - 2026-11-28 (feat/rust-core-v0.3)
- Remediated P0/P1 Rust workspace defects, fixed Clippy warnings, and guarded `undefined` repository handling in Node.js `DirectoryResolver` and `ActivationPlanner`.

## [0.3.0] - 2026-11-28 (feat/rust-core-v0.3)
- Initial 13-crate Rust core workspace implementation alongside V0.2 Node.js baseline.

## [0.2.0] - Frozen Baseline
- Node.js V0.2 routing, ranking, security, orchestration, and lifecycle engine (`33/33` tests passing).
