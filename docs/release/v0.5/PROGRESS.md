# Skill Router V0.5 — Progress Ledger

**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**Base:** `c1ba5f828b4a83c36623d5bad91cce2a79b1998f` (V0.4 squash merge)  
**Protocol:** Inspect → Measure → Specify → Implement → Fault-inject → Benchmark → Review → Record

## Iteration 0 — M0 Static Baseline Audit & Failure Model

- **Task:** `V0.5-M0-STATIC-AUDIT`
- **Status:** Static source/evidence audit complete; runtime reproduction pending.
- **Inspected:** `crates/skill-lifecycle/src/lib.rs`, lifecycle crate dependencies, V0.4 ONNX evidence JSON/Markdown, V0.4 acceptance criteria.
- **Findings:**
  - Lifecycle ledger read-modify-write operations have no cross-process advisory lock.
  - Expected prior content-hash validation is not atomic with the subsequent ledger write.
  - Atomic temp-file rename does not by itself prove parent-directory entry durability.
  - Install replacement precedes ledger commit; process termination bypasses the in-process rollback path.
  - Concurrent verification can race with directory replacement.
  - V0.4 cold 3,242-skill indexing peak RSS of 1,249.8 MB is only documented in Markdown from a prior run, not independently represented in the current JSON evidence.
  - Retrieval relevance labels remain provisional author-curated (64 queries; 22 eval, of which 20 are positive).
- **Artifacts created:**
  - `docs/release/v0.5/M0_BASELINE_AUDIT.md`
  - `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md`
- **Runtime tests:** Not executed in this environment. No reproduction claim.
- **M0 exit:** NOT MET. Need a reproducible multi-process lost-update test, cross-platform lock semantics decision, crash-point fault-injection harness, and cold ONNX RSS reproduction with complete hardware/software metadata.
- **Next task:** `V0.5-M0-RUNTIME-REPRO` — establish executable reproductions and reference measurements before implementing locking or memory optimization.


## Iteration 1 — M0 Runtime Reproduction & Exit Gate
- **Task:** `V0.5-M0-RUNTIME-REPRO`
- **Status:** **PASS** (M0 Exit Gate satisfied)
- **Artifacts created/updated:**
  - `crates/skill-lifecycle/tests/m0_concurrency_repro.rs`
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs`
  - `crates/router-core/Cargo.toml`
  - `docs/release/v0.5/evidence/m0-cold-onnx-baseline.json`
  - `docs/release/v0.5/M0_BASELINE_AUDIT.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`
- **Runtime evidence:**
  - `test_m0_repro_concurrent_ledger_lost_update`: Reproduced lost update across 2 independent processes (`1` surviving entry `["skill-B"]` out of `2`).
  - `v05_cold_onnx_baseline --enforce-live`: Reproduced cold 3,242-skill ONNX indexing (`426,758.7 ms`, `7.60 texts/s`, `peak_rss_mb = 1114.5 MB`, `rss_after_sqlite_index_mb = 171.8 MB`).
- **Next task:** `V0.5-M1-LOCKING` — implement cross-process advisory locking, durable transaction intent/recovery, and multi-process/crash-recovery tests in `skill-lifecycle`.


## Iteration 2 — M1 Lifecycle Concurrency & Durability
- **Task:** `V0.5-M1-LOCKING`
- **Status:** **PASS**
- **Files modified/created:**
  - `crates/skill-lifecycle/Cargo.toml` (`fd-lock = "4"`)
  - `crates/skill-lifecycle/src/lib.rs`
  - `crates/skill-lifecycle/tests/m0_concurrency_repro.rs`
  - `crates/skill-lifecycle/tests/m1_durability_tests.rs`
  - `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`
- **Tests executed:** `cargo +stable-x86_64-pc-windows-gnu test -p skill-lifecycle` (`13/13` unit tests, `1/1` 4-process concurrency test, `3/3` M1 durability/crash/timeout/kill tests).
- **Next task:** `V0.5-M2-BOUNDED-RSS` — reduce cold 3,242-skill ONNX indexing peak RSS from `1,114.5 MB` to `<= 512 MB` via dynamic batch sequence padding + bounded batch size + streaming SQLite upserts.

---

## Iteration 3 — M2 Bounded Cold ONNX Indexing (`2026-12-04`)

- **Task:** `V0.5-M2-BOUNDED-RSS`
- **Status:** **PASS**
- **Files modified/created:**
  - `crates/skill-ranking/src/embedding_provider.rs` (`DEFAULT_INDEX_BATCH_SIZE = 16`, dynamic per-batch `seq_len`, `test_dynamic_seq_len_batch_matches_single_embedding`)
  - `crates/skill-ranking/src/lib.rs` (re-export `DEFAULT_INDEX_BATCH_SIZE`)
  - `crates/router-core/src/lib.rs` (chunked embedding & streaming SQLite persistence)
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs` (bounded `DEFAULT_INDEX_BATCH_SIZE = 16` + streaming upserts)
  - `docs/release/v0.5/evidence/m2-cold-onnx-bounded.json`
  - `docs/release/v0.5/evidence/m2-comparison.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md` (`V0.5-AC-05` -> `PASS`)
- **Measurements & Verification:**
  - `v05_cold_onnx_baseline --enforce-live --out m2-cold-onnx-bounded.json`: `peak_rss_mb = 224.97 MB` (down `-79.8%` from `1,114.54 MB`, well under `<= 512 MB`), `cold_embedding_compute_ms = 79,412.9 ms` (`40.82 texts/s`, `5.37x` faster than M0).
  - `test_dynamic_seq_len_batch_matches_single_embedding`: `PASS` (`max_diff < 1e-5` vs `embed_one`).
  - `v04_onnx_live_eval --enforce-live`: `real-repo:3242:eval` `neural_only` `MRR@10=0.735`, `Rec@10=0.817`, `nDCG@10=0.710` (zero retrieval regression).
- **Next task:** `V0.5-M3-RETRIEVAL-EVAL` — create `benchmarks/v0.5/real_queries_v3.json` (`90`+ verified queries, `tune`/`eval` split, fixed SHA-256) and `benchmarks/v0.5/review_protocol.md`, and run per-query + uncertainty retrieval evaluation.

---

## Iteration 4 — M3 Retrieval Evaluation Quality (`2026-12-04`)

- **Task:** `V0.5-M3-RETRIEVAL-EVAL`
- **Status:** **PASS**
- **Files modified/created:**
  - `benchmarks/v0.5/real_queries_v3.json` (`96` queries: `60` `tune` / `36` `eval`, `SHA-256: 57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`; `benchmarks/v0.4/real_queries.json` preserved untouched)
  - `benchmarks/v0.5/review_protocol.md`
  - `crates/router-core/Cargo.toml` & `crates/router-core/benches/v05_retrieval_eval.rs`
  - `docs/release/v0.5/evidence/m3-retrieval-eval.json` & `docs/release/v0.5/evidence/m3-retrieval-eval.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md` (`V0.5-AC-06` -> `PASS`)
- **Measurements (`eval` split, `36` queries):**
  - `bm25`: `MRR@10=0.464±0.135`, `Rec@10=0.551±0.128`, `nDCG@10=0.428±0.106`, `zero_hit=7`
  - `neural_only`: `MRR@10=0.735±0.111`, `Rec@10=0.874±0.073`, `nDCG@10=0.742±0.082`, `zero_hit=0`
  - `calibrated_w065`: `MRR@10=0.659±0.114`, `Rec@10=0.793±0.095`, `nDCG@10=0.661±0.085`, `zero_hit=1`
- **Next task:** `V0.5-CI-GATES` — run full local & cross-platform GitHub Actions CI gates and deliver final V0.5 release report.

---

## Iteration 5 — Local Quality Gates & Remote CI Push (`2026-12-04`)

- **Task:** `V0.5-CI-GATES`
- **Status:** **PASS (local gates and remote CI)** — remote cross-platform CI completed successfully
- **Local Gates Executed:**
  - `cargo fmt --all -- --check`: PASS
  - `cargo check --workspace --all-targets`: PASS
  - `cargo test --workspace`: PASS
  - `cargo test -p skill-ranking --features onnx`: PASS
  - `cargo test -p router-cli --features onnx --test offline_onnx_integration` (normal & `-- --ignored`): PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS
  - `cargo build --release -p router-cli`: PASS
  - `npm run test:legacy-archive`: `33/33` PASS
  - `node scripts/parity-harness.mjs --rust-bin target/release/skill-router.exe`: `7/7` PASS
- **GitHub Actions CI Run [`47398564514`](https://github.com/callmetechnophile/skills/actions/runs/47398564514)** (`headSha: 7dd884763da3dac148657734945085d5f46e15c8`, `conclusion: success`):
  - `Legacy V0.2 Reference Archive & Catalog Check (Node 20)`: PASS (`13s`)
  - `Legacy V0.2 Reference Archive & Catalog Check (Node 22)`: PASS (`8s`)
  - `Rust Core CI (ubuntu-latest)`: PASS (`1m18s`)
  - `Rust Core CI (windows-latest)`: PASS (`4m28s`)
  - `Rust Core CI (macos-latest)`: PASS (`2m41s`)
  - `Rust Performance Benchmarks (RUST-AC-17)`: PASS (`1m30s`)
  - `Linux Strict Network-Isolated Offline ONNX Test`: PASS (`2m32s`)
  - `Optional Live ONNX Model Verification`: SKIPPED (`workflow_dispatch`-gated)


---

## Iteration 6 — Release Documentation Reconciliation

- **Task:** `V0.5-RELEASE-DOCS`
- **Status:** **PASS**
- **Changes:**
  - Reconciled `V0.5_ENGINEERING_PLAN.md` with completed M0–M3 implementation and measured evidence.
  - Split retrieval evaluation completion from independent human annotation in `V0.5_ACCEPTANCE_CRITERIA.md`; AC-08 remains **NOT VERIFIED** because no external annotators participated.
  - Updated the README roadmap to implementation complete / release review, with the provisional annotation limitation visible.
  - Corrected Iteration 5 status to reflect the completed remote CI run.
- **Release caveats:**
  - Retrieval dataset remains `provisional-author-curated-blinded-protocol-defined`; metrics are not independently human-validated.
  - Optional Live ONNX Model Verification was skipped in push-triggered CI; Linux network-isolated offline ONNX verification passed.
  - Pull request review and merge approval remain outstanding.

---

## Iteration 7 — Final PR #6 Code Review & Stage 6 Crash-Recovery Fix (`2026-12-05`)

- **Task:** `V0.5-FINAL-PR-REVIEW`
- **Status:** **PASS**
- **Confirmed Defect Fixed:**
  - `crates/skill-lifecycle/src/lib.rs` (`InstalledTracker::install_skill_impl`, Stage 6): `load_ledger()` ran before `recover_pending_transactions_unlocked()`, so re-running `install_skill` (without `--force`) after a crash in `TxStage::Prepared` post-`FilesystemReplace` failed with `OverwriteRefused` instead of recovering. Fixed by invoking `self.recover()?` at the start of Stage 6, with regression test `test_install_skill_recovers_prepared_tx_before_stage6_overwrite_check`.
- **Local Validation (post-fix):**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`: PASS
  - `cargo test --workspace`: `64` passed, `0` failed, `1` ignored (`skill-lifecycle`: `14` unit + `1` `m0_concurrency_repro` + `3` `m1_durability_tests`)
  - `cargo test -p skill-ranking --features onnx`: `9` passed, `0` failed, `2` ignored; `test_dynamic_seq_len_batch_matches_single_embedding --ignored`: `1` passed
  - `cargo test -p router-cli --features onnx --test offline_onnx_integration`: `1` passed, `1` ignored; `-- --ignored`: `1` passed
  - `npm run test:legacy-archive` (`Node v22.22.3`): `33/33` passed

---

## Iteration 9 — Final V0.5 Hardening, Swarm Audit & Remediation (`2026-12-05`)

- **Task:** `V0.5-FINAL-REMEDIATION`
- **Status:** **PASS (local gates & benchmark/eval reproduction)**
- **Swarm Audits Completed:** `LIFECYCLE_FINAL_AUDIT.md`, `RETRIEVAL_FINAL_AUDIT.md`, `INDEXING_FINAL_AUDIT.md`, `CI_FINAL_AUDIT.md`, `INDEPENDENT_FINAL_REVIEW.md`, `FINAL_REMEDIATION_AUDIT.md`, `FINAL_VALIDATION_REPORT.md`.
- **Remediation Commits:**
  - `78116ed8`: Fix P0 `FailStage::FilesystemReplaceBackupRestore` in `replace_res`.
  - `e27c337a`: Fix P1 same-hash reinstall `tx_id` disambiguation & Stage 8 TOCTOU destination re-validation.
  - `2682f9f2`: Fix P2 `staging_dir` error cleanup, `Committed` journal preservation on backup cleanup failure, `installation_path`/`skill_name == "."` guards, collision-safe quarantine, and child-process `kill()` crash-point test.
  - `d039e3e1`: Fix P1/P2 `search_catalogue` cache read & `embed_batch` fallback diagnostics, `content_sha256` validation, WordPiece `MAX_WORD_CHARS = 200` cap, `m2-comparison.md` M0 single-query latency reconciliation, and `review_protocol.md` typo.
- **Reproduced Evidence:**
  - `m2-cold-onnx-bounded.json`: `173.21 MB` peak RSS, `73.83 s` cold compute, `43.91 texts/s`.
  - `m3-retrieval-eval.json`: `eval` `neural_only` `MRR@10=0.735`, `Rec@10=0.874`, `nDCG@10=0.742` (`V0.5-AC-08` remains `NOT VERIFIED`).

---

## Iteration 8 — P1 Durability & P2 Cache-Diagnostics Fixes (`2026-12-05`)

- **Task:** `V0.5-P1-DURABILITY-FIXES`
- **Status:** **PASS**
- **Root Causes & Fixes:**
  1. **P1 — Incomplete rollback journal preservation** (`crates/skill-lifecycle/src/lib.rs`, Stage 8 `LedgerCommit` error path): Previously deleted `.skill-router-tx.json` unconditionally even when destination removal or backup restoration failed. Now tracks each rollback step (`RollbackDestRemove`, `RollbackBackupRestore`), verifies post-rollback filesystem state, deletes `.skill-router-tx.json` only after complete rollback, and otherwise preserves the `Prepared` journal and backup/staging data while returning `LifecycleError::TransactionFailed { stage: "LedgerCommitRollbackIncomplete", ... }` with `tx_id` and journal path.
  2. **P1 — Incomplete committed transaction recovery** (`crates/skill-lifecycle/src/lib.rs`, `recover_pending_transactions_unlocked`): Previously skipped destination hash verification when `dest_dir` was missing or not a directory, deleting backup/staging/journal and returning `Ok(())`. Now requires `dest_dir` to exist as a directory (`symlink_metadata` + `file_type().is_dir()`) and match `expected_hash` before cleaning up backup, staging, and `.skill-router-tx.json`; missing, non-directory, or hash-mismatched destinations return `LifecycleError::TamperDetected` and preserve the journal and backup.
  3. **P2 — Best-effort embedding persistence diagnostics** (`crates/router-core/src/lib.rs`, `search_catalogue` / `persist_embedding_chunk_best_effort`): Replaced silent `let _ = store.upsert_embeddings_batch(&chunk_persist)` with structured `tracing::warn!` logging and `EnterpriseSearchResult.cache_warnings` while keeping in-memory search functional.
- **New Regression Tests:**
  - `skill-lifecycle::tests::test_successful_rollback_after_ledger_commit_failure_removes_journal`
  - `skill-lifecycle::tests::test_incomplete_rollback_on_dest_remove_failure_preserves_journal_and_recovers`
  - `skill-lifecycle::tests::test_incomplete_rollback_on_backup_restore_failure_preserves_journal_and_recovers`
  - `m1_durability_tests::test_m1_committed_recovery_rejects_missing_and_non_dir_and_hash_mismatch_preserving_backup`
  - `router_core::tests::test_best_effort_embedding_persistence_records_diagnostic_warning`
- **Local Validation (post-fix):**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`: PASS
  - `cargo test --workspace`: `69` passed (`17` `skill-lifecycle` unit + `1` `m0_concurrency_repro` + `4` `m1_durability_tests` + `6` `router-core` + `41` across remaining crates), `0` failed, `1` ignored
  - `cargo test -p skill-ranking --features onnx`: `9` passed, `0` failed, `2` ignored; `-- test_dynamic_seq_len_batch_matches_single_embedding --ignored`: `1` passed
  - `cargo test -p router-cli --features onnx --test offline_onnx_integration`: `1` passed, `1` ignored; `-- --ignored`: `1` passed
  - `npm run test:legacy-archive` (`Node v22.22.3`): `33/33` passed

---

## Iteration 9 — Final V0.5 Hardening, Swarm Audit & Remediation (`2026-12-05`)

- **Task:** `V0.5-FINAL-REMEDIATION`
- **Status:** **PASS (local gates & benchmark/eval reproduction)**
- **Swarm Audits Completed:** `LIFECYCLE_FINAL_AUDIT.md`, `RETRIEVAL_FINAL_AUDIT.md`, `INDEXING_FINAL_AUDIT.md`, `CI_FINAL_AUDIT.md`, `INDEPENDENT_FINAL_REVIEW.md`, `FINAL_REMEDIATION_AUDIT.md`, `FINAL_VALIDATION_REPORT.md`.
- **Remediation Commits:**
  - `78116ed8`: Fix P0 `FailStage::FilesystemReplaceBackupRestore` in `replace_res`.
  - `e27c337a`: Fix P1 same-hash reinstall `tx_id` disambiguation & Stage 8 TOCTOU destination re-validation.
  - `2682f9f2`: Fix P2 `staging_dir` error cleanup, `Committed` journal preservation on backup cleanup failure, `installation_path`/`skill_name == "."` guards, collision-safe quarantine, and child-process `kill()` crash-point test.
  - `d039e3e1`: Fix P1/P2 `search_catalogue` cache read & `embed_batch` fallback diagnostics, `content_sha256` validation, WordPiece `MAX_WORD_CHARS = 200` cap, `m2-comparison.md` M0 single-query latency reconciliation, and `review_protocol.md` typo.
- **Reproduced Evidence:**
  - `m2-cold-onnx-bounded.json`: `173.21 MB` peak RSS, `73.83 s` cold compute, `43.91 texts/s`.
  - `m3-retrieval-eval.json`: `eval` `neural_only` `MRR@10=0.735`, `Rec@10=0.874`, `nDCG@10=0.742` (`V0.5-AC-08` remains `NOT VERIFIED`).

---

## Iteration 10 — CodeRabbit Review & Remediation (`2026-12-05`)

- **Task:** `V0.5-CODERABBIT-REMEDIATION`
- **Status:** **PASS**
- **CodeRabbit Review:** `https://github.com/callmetechnophile/skills/pull/6#pullrequestreview-6205063360` (`575101c2`)
- **Fixes Applied (`crates/skill-lifecycle/src/lib.rs`):**
  - Split `validate_relative_dir_path` from `validate_relative_skill_path` so directory names with extensions (e.g. `my-tool.bin`) are not blocked (`test_skill_dir_with_blocked_extension_name_verifies_and_installs`).
  - Added `remove_path_any` for regular-file backups under `--force` (`test_force_install_over_regular_file_cleans_backup_and_recovers`).
  - Added read-only fallback in `with_shared_lock` (`test_shared_lock_succeeds_in_readonly_ledger_dir`).
  - Prevented post-rename `sync_parent_dir` failure from rolling back `dest_abs_dir` after ledger publication (`LedgerPostPublishSync`).
  - Added `test_real_installer_child_kill_after_replace_before_commit_recovers` pausing the real installer pipeline after `FilesystemReplace` and killing the child process.
- **Local Validation (post-fix):** `cargo fmt --all -- --check` PASS, `cargo clippy --workspace --all-targets --all-features -- -D warnings` PASS, `cargo test -p skill-lifecycle`: `27/27` unit + `1/1` `m0_concurrency_repro` + `5/5` `m1_durability_tests` PASS.

---

## Iteration 11 — Remaining CodeRabbit Minor Fixes & Doc Reconciliation (`2026-12-06`)

- **Task:** `V0.5-CODERABBIT-MINOR-AND-DOCS`
- **Status:** **PASS**
- **Fixes Applied:**
  - `crates/skill-lifecycle/src/lib.rs`: Added `pause_before_stage8_lock_ready` / `pause_before_stage8_lock_resume` deterministic barrier so `test_stage8_toctou_rejects_untracked_dest_appearing_before_lock` reaches Stage 8 before creating untracked `dest_dir`.
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs`: Changed default `--out` to `m2-cold-onnx-current.json` and switched macOS `measure_peak_rss_mb` to `getrusage(RUSAGE_SELF, ...)` (`ru_maxrss` in bytes on Darwin, `-1.0` on failure).
  - `crates/router-core/benches/v05_retrieval_eval.rs`: Returned `ExitCode::from(1)` when `--enforce-live` is passed without `--features onnx`, and filtered `grade > 0` for positive-query classification and recall denominator.
  - Reconciled `M0_BASELINE_AUDIT.md`, `LIFECYCLE_FAILURE_MODEL.md`, `m2-comparison.md`, `m3-retrieval-eval.md`, `FINAL_REMEDIATION_AUDIT.md`, `V0.5_ENGINEERING_PLAN.md`, `V0.5_ACCEPTANCE_CRITERIA.md`, `FINAL_VALIDATION_REPORT.md`, and `PROGRESS.md`.
- **Local Validation (post-fix):** `fmt` PASS, `check` PASS, `clippy --all-targets --all-features -- -D warnings` PASS, `build` PASS, `test --workspace` (`84` passed, `0` failed, `1` ignored), `--features onnx` (`skill-ranking` `9` passed + `1` `--ignored` parity; `router-cli` `1` passed + `1` `--ignored` offline determinism), `npm run test:legacy-archive` (`33/33` PASS).

---

## Iteration 12 — Post-Merge Dangling-Symlink Fix (PR #7), Annotation Package & V0.5 Release Decision (`2026-12-06`)

- **Task:** `V0.5-POST-MERGE-CLOSURE`
- **Status:** **COMPLETE (Engineering merged; `V0.5-AC-08` `NOT VERIFIED`; `v0.5.0` untagged)**
- **PR #6 Merge:** Squash-merged into `main` at `e29d41b88ea494908c1b5bfb33b210d9f12da8e3` under the PR #6-only owner-authorized review exception; Issue #5 closed (`COMPLETED`).
- **Workstream A/B (PR #7 -> `main` @ `7e6c8cd9c4d37457ada638e801335177dac92bb2`):** Fixed dangling-symlink rollback & verification in `crates/skill-lifecycle/src/lib.rs` (`path_exists_no_follow` / `remove_path_any`), added 3 regression tests, verified local gates (`fmt`, `check`, `clippy`, `build`, `test --workspace`, `--features onnx`, `npm run test:legacy-archive` `33/33`), CI Run [`47566170022`](https://github.com/callmetechnophile/skills/actions/runs/47566170022) **PASS**, and `CodeRabbit` check-run **PASS** (`3m59s`, 0 findings).
- **Workstream C (Annotation Package):** Built `benchmarks/v0.5/annotation_package/` (`ANNOTATOR_INSTRUCTIONS.md`, `build_annotation_package.py`, `score_annotations.py`, `blinded_candidates.json` for `96` queries / `532` pairs, `reviewer_a_template.csv`, `reviewer_b_template.csv`). `V0.5-AC-08` remains `NOT VERIFIED` pending external reviewers.
- **Workstream D (V0.6 Confidence Calibration):** Opened [Issue #8](https://github.com/callmetechnophile/skills/issues/8) documenting per-query min-max normalization over-scoring (`0.7525–0.9473` on negative queries).
- **Workstream E (Release Decision):** Reconciled `CHANGELOG.md` and `docs/release/v0.5/` reports; left `v0.5.0` untagged per Case B until external annotation is completed or an engineering-only tag is explicitly authorized.
