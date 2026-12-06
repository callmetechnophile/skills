# Skill Router — P0 / P1 / P2 Remediation Ledger

**Target Version:** `1.0.0-rc.1`  
**Integration Branch:** `feat/remediation-master` (from `release/v1-candidate`)  
**Primary Branch:** `main` (`ec02cd13` — untouched)

## P0 — Release-Blocking Engineering

| ID | Task | Status | Evidence / Resolution |
| :--- | :--- | :--- | :--- |
| **P0.1** | Security Integrity | **PASS** | Commit SHA recording, supporting-file scanning, monotonic trust-status escalation, strict `APPROVED`/`RESTRICTED` allowlist in `commit_verified_ledger_record_unlocked`, expanded `SEC-DESTRUCT-001` / `SEC-OBFUSC-001` / `SEC-PIPE-001`, adversarial + false-positive corpus (`skill-security`: 5/5 passed). |
| **P0.2** | Filesystem & Lifecycle Safety | **PASS** | Ancestor containment in install + `Install`/`RolledBack` recovery (`staging_rel`, `backup_rel`, `dest_rel`), Windows invalid segments (`CON`..`LPT9`, `<>:"|?*`, trailing spaces/dots), dangling symlinks, atomic WAL recovery, concurrent locking (`skill-lifecycle`: 44 unit + 1 `m0` + 5 `m1` passed). |
| **P0.3** | Embedding Cache Integrity | **PASS** | `model_id@revision` cache key, empty `model_id`/`content_sha256` & `dims != vector.len()` rejection in `upsert_embeddings_batch` and `get_embeddings_for_ids`, NaN/Inf rejection in `cosine_similarity_unit`, batch mismatch fallback tested in `router-core`. |
| **P0.4** | Retrieval Correctness | **PASS** | NaN/Inf param sanitization (`HybridRetrievalBackend` + `HybridRanker`), `limit=0`, ID dedup, deterministic `id` tie-breaking, rank-1 abstention (`top_confidence < 0.42`), fail-closed compatibility (`skill-ranking`: 29/29 passed). |
| **P0.5** | Network Isolation | **PASS** | `--no-network` propagated to `SkillRouter.tracker` (`InstalledTracker::with_config` on `.installed-skills.json`), `SKILL_ROUTER_REGISTRY_URL` / `SKILL_ROUTER_GITHUB_API_BASE` / `SKILL_ROUTER_GITHUB_RAW_BASE` supported, no hidden network calls, `--no-network --reset` non-mutating. |
| **P0.6** | Catalogue Consistency | **PASS** | Synchronized `doc_count`, trimmed/deduped FTS tags, single-char FTS token preservation (`"C language"`), `ORDER BY tag ASC` in `group_concat`, `rebuild_corrupted_index` test (`skill-discovery`: 8/8 passed). |
| **P0.7** | Integration Stability | **PASS** | V0.6 (`f8a67d9f`) + remediation (`2f1136bf`) + V1 RC (`40f21b75`) + P0/P1/P2 fixes integrated cleanly on `feat/remediation-master`; 136 Rust tests, 7/7 parity, 7/7 router index, 33/33 legacy, 17/17 Python pipeline tests pass. |

## P1 — Production Readiness

| ID | Task | Status | Evidence / Resolution |
| :--- | :--- | :--- | :--- |
| **P1.1** | Supply Chain | **PASS (CI-enforced)** | Added `deny.toml` and `supply-chain-audit` job in `.github/workflows/test.yml` (`cargo-audit`, `cargo-deny`, `dependency-review-action`, secret pattern scan); pinned all GitHub Actions to 40-char commit SHAs; added `--locked` and `--all-features` to CI. Local `cargo-audit`/`cargo-deny` binaries not installed in Windows sandbox. |
| **P1.2** | Release Workflow | **PASS (CI-enforced)** | Hardened `.github/workflows/release.yml` for all 4 targets (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`), enabled `aarch64-apple-darwin` native smoke test, added archive structure & `+x` permission checks, `CHANGELOG.md` tag check, all-4-target presence check, and `sha256sum -c SHA256SUMS.txt`. |
| **P1.3** | Installation & Upgrade Reliability | **PASS** | Verified release binary `--version`, `--help`, `sort --json`, `index --import-json` validation, `doctor`, `inspect`, `remove-skill`, `recover`, `verify-skills`, and `INSTALLATION_AND_RELEASE_GUIDE.md` commands. |
| **P1.4** | Runtime Reliability | **PASS** | Missing/corrupt ONNX model fallback, missing `ORT_DYLIB_PATH`, corrupt SQLite DB, timeout (`TIMEOUT` in `SkillsDirectoryRegistry::sync_catalog`), GitHub 429/403 rate limit (`UpstreamRateLimited` in `fetch_skill_file_bytes`), permission & lock timeout handling verified. |
| **P1.5** | Performance | **PASS** | Enforced `router_benchmarks` (`Cold-start` P95=`0.131ms` < 20ms, `BM25 10k` P95=`10.728ms` < 50ms); `v04_sqlite_benchmarks.rs` covers 1k/10k/100k synthetic; `v06_confidence_eval.rs` covers 3,241 real skills. |
| **P1.6** | Evaluation Integrity | **PASS** | V0.6 calibration & abstention preserved untouched; V0.5 AC-08 annotation package (`validate_package.py`: 96 queries, 532 pairs, 0 leaks; `test_annotation_pipeline.py`: 17/17) preserved; external AC-08 review remains **DEFERRED**. |
| **P1.7** | Release Documentation | **PASS** | Updated `README.md`, `AGENTS.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, `CONTRIBUTING.md`, `.env.example`, `INSTALLATION_AND_RELEASE_GUIDE.md`, and created all V1 release reports. |

## P2 — Product Quality & Developer Experience

| ID | Task | Status | Evidence / Resolution |
| :--- | :--- | :--- | :--- |
| **P2.1** | CLI Experience | **PASS** | Removed duplicate `--no-network` on `route`, added `conflicts_with` on `--neural`/`--no-neural`, replaced hardcoded empty-arg usage with `Cli::command().print_help()`, structured JSON error output on `--json` failures. |
| **P2.2** | Developer Experience | **PASS** | `cargo doc --workspace --no-deps --locked` builds cleanly; `ARCHITECTURE.md`, `CONTRIBUTING.md`, `.env.example` added. |
| **P2.3** | Unicode & Internationalization | **PASS** | Added Unicode alphanumeric + combining-mark/joiner tokenization in `LexicalMatcher`, char-window n-grams + short-query sizing in `EmbeddingMatcher`, and Latin accent folding + Unicode handling in `WordPieceTokenizer` (tested for Indic, CJK, accented Latin, single-char, punctuation). |
| **P2.4** | Performance & Memory Optimization | **PASS** | Eliminated N+1 per-record tag queries in `SqliteCatalogueStore::list_paginated` using inline `group_concat` subquery with deterministic `ORDER BY tag ASC`. |
| **P2.5** | Observability | **PASS** | Diagnostics (`doctor`, `catalog-stats`, `model-info`), structured JSON errors, and non-secret logging preserved. |
| **P2.6** | Compatibility | **PASS** | `parity-harness.mjs` 7/7, `test:legacy-archive` 33/33, `verify:router` 3,241 skills, `test:router` 7/7, and `cli_integration` 12/12 all pass. |
| **P2.7** | Final UX Polish | **PASS** | Removed stale `0.5.0-rc.1` refs from `AGENTS.md` and `INSTALLATION_AND_RELEASE_GUIDE.md`, aligned archive & clippy docs, added binary rollback & env-var docs. |
