# V0.5 Final Remediation Audit

**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**Audit Baseline HEAD:** `a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`  
**Swarm Deliverables:**
- `docs/architecture/v0.5/LIFECYCLE_FINAL_AUDIT.md`
- `docs/architecture/v0.5/RETRIEVAL_FINAL_AUDIT.md`
- `docs/architecture/v0.5/INDEXING_FINAL_AUDIT.md`
- `docs/release/v0.5/CI_FINAL_AUDIT.md`
- `docs/release/v0.5/INDEPENDENT_FINAL_REVIEW.md`

---

## Finding Matrix

| Finding ID | Severity | Affected Component | Root Cause | Proposed Correction | Regression Test | Final Status | Commit |
|---|---|---|---|---|---|---|---|
| **REM-01** | **P0** | `crates/skill-lifecycle/src/lib.rs` (`install_skill_impl` `replace_res`) | `replace_res` only matched `FailStage::FilesystemReplace`, not `FailStage::FilesystemReplaceBackupRestore`, causing `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` to succeed and panic on `.unwrap_err()` across Ubuntu/Windows/macOS CI (`47546999869`, `47547004767`). | Match `FailStage::FilesystemReplace \| FailStage::FilesystemReplaceBackupRestore` in `replace_res`. | `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` | **FIXED** | `78116ed8` |
| **REM-02** | **P1** | `crates/skill-lifecycle/src/lib.rs` (`recover_pending_transactions_unlocked`) | `committed_in_ledger` matched `(skill_id, expected_hash)` without `tx_id`, misclassifying a crashed same-hash reinstall in `Prepared` state as `Committed` and failing with `TamperDetected`. | Add backward-compatible `#[serde(rename = "lastTxId", default)] last_tx_id: Option<String>` on `InstalledSkill` and match `last_tx_id == Some(tx.tx_id)`. | `test_crashed_same_hash_reinstall_rolls_back_to_backup` | **FIXED** | `e27c337a` |
| **REM-03** | **P1** | `crates/skill-lifecycle/src/lib.rs` (`install_skill_impl` Stage 8) | Stage 8 TOCTOU check re-validated `locked_expected_prev` but omitted `dest_abs_dir` untracked/tamper re-validation under `with_exclusive_lock`. | Re-check untracked/locally-modified `dest_abs_dir` inside `with_exclusive_lock` when `!options.force`. | `test_stage8_toctou_rejects_untracked_dest_appearing_before_lock` | **FIXED** | `e27c337a` |
| **REM-04** | **P1** | `crates/router-core/src/lib.rs` (`search_catalogue`) | `if let Ok(vecs) = prov.embed_batch(&refs)` silently dropped all 16 skills in a chunk if any skill exceeded `MAX_INPUT_BYTES` (16 KB). | Surface `embed_batch` failure in `tracing::warn!` + `cache_warnings` and fall back to per-item `embed_one`. | `test_chunk_embedding_fallback_preserves_valid_neighbors` | **FIXED** | `d039e3e1` |
| **REM-05** | **P1** | `docs/release/v0.5/evidence/m2-comparison.md` | M0 single-query latencies were listed as `7.90 ms` / `5.84 ms` instead of `132.70 ms` / `123.04 ms` recorded in `m0-cold-onnx-baseline.json:19-20`. | Reconcile `m2-comparison.md` with `m0-cold-onnx-baseline.json` and freshly reproduced `m2-cold-onnx-bounded.json`. | Re-verified against JSON | **FIXED** | `d039e3e1` |
| **REM-06** | **P2** | `crates/skill-lifecycle/src/lib.rs` & `m1_durability_tests.rs` | Leaked `staging_dir` on Stage 8 lock/recovery errors; post-commit journal deleted even if `backup_dir` cleanup failed; unchecked quarantine rename; unvalidated `installation_path` / `skill_name == "."`; missing child-process `kill()` crash-point test. | Guard `staging_dir` cleanup, preserve `Committed` journal if `backup_dir` cleanup fails, validate `installation_path` & `skill_name`, collision-safe quarantine path, and add child-process `kill()` + fresh-install replace tests. | `test_invalid_installation_path_and_dot_skill_name_rejected`, `test_fresh_install_filesystem_replace_failure_cleans_staging_and_journal`, `test_m1_child_process_kill_mid_prepared_tx_recovers_backup` | **FIXED** | `2682f9f2` |
| **REM-07** | **P2** | `crates/router-core/src/lib.rs` & `crates/skill-ranking/src/embedding_provider.rs` | `get_embeddings_for_ids` errors silently ignored; `content_sha256` never checked on cache read; $O(L^2)$ WordPiece loop on long unbroken tokens. | Surface `get_embeddings_for_ids` warnings, validate `content_sha256` on read, cap `MAX_WORD_CHARS = 200` in WordPiece. | `test_wordpiece_tokenizer_and_embedding_validation`, `test_chunk_embedding_fallback_preserves_valid_neighbors` | **FIXED** | `d039e3e1` |
| **REM-08** | **P2** | `benchmarks/v0.5/review_protocol.md` & V0.5 release docs | `review_protocol.md:9` typo (`"4"` vs `6` negative queries); `V0.5_ACCEPTANCE_CRITERIA.md`, `V0.5_ENGINEERING_PLAN.md`, `PROGRESS.md`, and `FINAL_VALIDATION_REPORT.md` need reconciliation. | Fixed `review_protocol.md:9`; reconciled all V0.5 release docs and created `FINAL_VALIDATION_REPORT.md`. | Doc & SHA verification | **FIXED** | `d039e3e1` + final doc commit |
| **REM-09** | **DEFERRED (V0.6)** | `crates/skill-ranking/src/retrieval_backend.rs` | Per-query min-max normalization + `0.33–0.35` floor yields `0.7525–0.9473` `top1_score` on out-of-domain negative queries; `V0.5-AC-08` external blinded annotation not executed. | Explicitly documented as V0.5 known limitation & V0.6 scope; `V0.5-AC-08` remains `NOT VERIFIED`. | `m3-retrieval-eval.json` | **DOCUMENTED** | N/A |

---

## CodeRabbit Automated Review Record (`575101c2`)

- **Review URL:** `https://github.com/callmetechnophile/skills/pull/6#pullrequestreview-6205063360`
- **Reviewed SHA:** `575101c255632821b5240be9d3d5fdae6d5e0c69`
- **Actionable Findings (10 Major) & Dispositions:**
  1. `lib.rs:837` (binary extension ban applied to `installation_path` directories): **FIXED** — split `validate_relative_dir_path` (no file-extension ban) from `validate_relative_skill_path`; added `test_skill_dir_with_blocked_extension_name_verifies_and_installs`.
  2. `lib.rs:1758` (regular-file backup with `--force` breaks `remove_dir_all`): **FIXED** — added `remove_path_any()` handling both dirs and files in post-commit cleanup and `recover_pending_transactions_unlocked()`; added `test_force_install_over_regular_file_cleans_backup_and_recovers`.
  3. `lib.rs:453-458` (`with_shared_lock` failing in read-only ledger directories): **FIXED** — added read-only fallback opening existing `.lock` read-only or permitting read-only `f()` when `.lock` is absent in a read-only dir; added `test_shared_lock_succeeds_in_readonly_ledger_dir`.
  4. `lib.rs:716` (post-rename `sync_parent_dir` failure rolling back `dest_abs_dir` after ledger publication): **FIXED** — Stage 8 checks if `tx_id` is already published on non-conflict errors and preserves `dest_abs_dir` + `Committed` journal (`LedgerPostPublishSync`).
  5. `m1_durability_tests.rs:338-356` (child `kill()` test constructed journal manually): **FIXED** — added `test_real_installer_child_kill_after_replace_before_commit_recovers` pausing the real `install_skill_with_hooks` pipeline after `FilesystemReplace` and killing the child process.
  6. `lib.rs:1313` (Stage 6 `recover()` outside Stage 8 lock): **JUSTIFIED / SAFE** — Stage 8 re-runs `recover_pending_transactions_unlocked()` and full `dest_abs_dir`/ledger TOCTOU re-validation inside `with_exclusive_lock`; kept Stage 6 `recover()` to prevent premature `OverwriteRefused` on stale journals.
  7. `lib.rs:395-400` (`sync_parent_dir` no-op on Windows): **DOCUMENTED (P3)** — Windows cannot `sync_all()` a directory handle (`ERROR_ACCESS_DENIED`); documented in `LIFECYCLE_FAILURE_MODEL.md`.
  8. `lib.rs:1389-1390`, `1481-1482`, `1482` (staging/power-loss OS-sync boundaries): **MITIGATED / DOCUMENTED** — added best-effort `sync_parent_dir(&dest_abs_dir)` after `FilesystemReplace`; full power-loss cross-resource OS atomicity remains explicitly outside V0.5 scope.
