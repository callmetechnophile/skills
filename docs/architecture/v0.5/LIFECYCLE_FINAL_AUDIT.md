# V0.5 Lifecycle Reliability Final Audit

**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**HEAD:** `a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`  
**Scope Inspected:**
- `crates/skill-lifecycle/src/lib.rs` (lines 1–3532)
- `crates/skill-lifecycle/tests/m0_concurrency_repro.rs` (lines 1–72)
- `crates/skill-lifecycle/tests/m1_durability_tests.rs` (lines 1–325)
- `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md` (lines 1–74)
- `crates/skill-registry/src/lib.rs` (`compute_directory_sha256`, lines 113–124)
- Commit `d5a3a3eda8e5d8e42afc8638c4b77bc87582a57d` (`fix(v0.5): preserve transaction journal on replace rollback failure`)

> **Verification Note:** Local `cargo test -p skill-lifecycle` could not link in this Windows environment because MSVC `link.exe` is not on `PATH`. All findings below are established from direct static inspection of the current files and `git show d5a3a3ed`.

---

## 1. Executive Summary

The M1 lifecycle architecture (`fd-lock` v4 advisory locking + `.skill-router-tx.json` intent journaling + `Prepared`/`Committed`/`RolledBack` recovery) closes the primary M0 lost-update and crash-blessing hazards. However, the audit identified **1 P0 CI-blocking test-hook bug** introduced in commit `d5a3a3ed`, **2 P1 correctness/concurrency bugs**, **5 P2 reliability/security/coverage gaps**, and **3 P3 platform/hygiene items**.

| Severity | Count | Summary |
|---|---|---|
| **P0** | 1 | `FailStage::FilesystemReplaceBackupRestore` is not matched in `replace_res`, causing `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` to fail in CI |
| **P1** | 2 | `committed_in_ledger` misclassifies crashed same-hash reinstalls; Stage 8 TOCTOU check omits `dest_abs_dir` untracked/tamper re-validation |
| **P2** | 5 | Leaked `.staging.*`/`.backup.*` directories; `exists()`/`is_dir()` vs `symlink_metadata()` gaps; unchecked quarantine rename; unvalidated `installation_path` / `skill_name == "."`; uncovered `FailStage`s and child-process crash points |
| **P3** | 3 | Windows `sync_parent_dir` no-op & directory rename constraints; `with_shared_lock` requiring write open; `tx_intent_path` vs `lock_file_path` anchoring |

---

## 2. Root Cause: Commit `d5a3a3ed` CI Failure

### [P0] `FailStage::FilesystemReplaceBackupRestore` never triggers `FilesystemReplace` failure path
- **Location:** `crates/skill-lifecycle/src/lib.rs:1407-1412`, `crates/skill-lifecycle/src/lib.rs:1424-1433`, `crates/skill-lifecycle/src/lib.rs:3427-3474`
- **Evidence:**
  Commit `d5a3a3ed` added `FailStage::FilesystemReplaceBackupRestore` (line 187) and `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` (lines 3427–3474). However, in `install_skill_impl`, `replace_res` only checks `FailStage::FilesystemReplace`:
  ```rust
  #[cfg(test)]
  let replace_res = if hooks.fail_stage == Some(FailStage::FilesystemReplace) {
      Err(std::io::Error::other("Injected FilesystemReplace failure"))
  } else {
      std::fs::rename(&staging_dir, &dest_abs_dir)
  };
  ```
  When `hooks.fail_stage` is `Some(FailStage::FilesystemReplaceBackupRestore)`, `replace_res` executes `std::fs::rename(&staging_dir, &dest_abs_dir)`, which **succeeds** because `dest_abs_dir` was already moved to `backup_dir` at line 1397. The `if let Err(e) = replace_res` block (lines 1416–1497) containing the `FilesystemReplaceBackupRestore` injection (line 1425) is never entered. `install_skill_with_hooks` commits `v2` to the ledger, deletes `backup_dir` and `.skill-router-tx.json`, and returns `Ok(record)`, causing `.unwrap_err()` at line 3446 to panic on all platforms (Ubuntu, Windows, macOS).
- **Recommended Fix:**
  Match both variants at `crates/skill-lifecycle/src/lib.rs:1408` (mirroring the `matches!` pattern used for `LedgerCommit` and `Rollback*` at lines 1541–1547):
  ```rust
  let replace_res = if matches!(
      hooks.fail_stage,
      Some(FailStage::FilesystemReplace) | Some(FailStage::FilesystemReplaceBackupRestore)
  ) {
      Err(std::io::Error::other("Injected FilesystemReplace failure"))
  } else {
      std::fs::rename(&staging_dir, &dest_abs_dir)
  };
  ```

---

## 3. Detailed Findings (P1–P3)

### [P1] `committed_in_ledger` misclassifies a crashed same-hash reinstall as `Committed`
- **Location:** `crates/skill-lifecycle/src/lib.rs:541-556`, `crates/skill-lifecycle/src/lib.rs:592-605`
- **Evidence:**
  In `recover_pending_transactions_unlocked`:
  ```rust
  let ledger = self.load_ledger_unlocked()?;
  let committed_in_ledger = ledger
      .installed
      .iter()
      .any(|s| s.skill_id == tx.skill_id && s.content_hash == tx.expected_hash);

  if tx.stage == TxStage::Committed || committed_in_ledger {
  ```
  If a user reinstalls an already-installed skill at the **same** content hash (`expected_hash == prev_hash`, e.g., with `--force` or re-running `install_skill`), the ledger already contains `(tx.skill_id, tx.expected_hash)` **before** the transaction commits. If the process crashes after `rename(&dest_abs_dir, &backup_dir)` (line 1397) and before `rename(&staging_dir, &dest_abs_dir)` (line 1411):
  1. `tx.stage` is `TxStage::Prepared`, `dest_dir` does not exist, and `backup_dir` holds the valid prior install.
  2. On restart, `committed_in_ledger` evaluates to `true` because of the *prior* ledger entry.
  3. `recover()` enters the `Committed` branch (line 547), calls `symlink_metadata(&dest_dir)` (line 548), fails with `LifecycleError::TamperDetected`, and refuses to restore `backup_dir`—permanently wedging recovery.
- **Recommended Fix:**
  Disambiguate transactions from prior installs in the ledger (e.g., record a `tx_id` or monotonic generation/nonce in `PendingTx` and `InstalledSkill`, or check that `committed_in_ledger` only applies when `tx_id` matches the committed record).

### [P1] Stage 8 TOCTOU check omits `dest_abs_dir` untracked-directory and tamper re-validation
- **Location:** `crates/skill-lifecycle/src/lib.rs:1290-1312`, `crates/skill-lifecycle/src/lib.rs:1357-1372`
- **Evidence:**
  Stage 6 checks `dest_abs_dir` (untracked directory or local modification when `!options.force`) **without** holding the exclusive lock. Stage 7 writes staging files, and Stage 8 acquires `with_exclusive_lock` and re-checks only `locked_expected_prev != expected_prev_hash` (line 1364).
  If an untracked directory appears at `dest_abs_dir` (or an existing tracked directory is locally modified) between Stage 6 and Stage 8 while `!options.force`:
  - `locked_expected_prev == expected_prev_hash` still passes.
  - Line 1372 sets `had_existing_dir = dest_abs_dir.exists()` (`true`), moves the untracked/modified directory to `backup_dir`, replaces it, and deletes `backup_dir` at line 1688—silently overwriting an untracked or locally modified directory without `--force`.
- **Recommended Fix:**
  Re-run the `!options.force` destination check (`dest_abs_dir` untracked / `compute_directory_sha256` match) inside `with_exclusive_lock` right after `locked_expected_prev` is checked (before `write_tx_intent_unlocked`), cleaning up `staging_dir` on rejection.

### [P2] Orphaned `.staging.<uuid>` and `.backup.<tx_id>` directory leaks on error paths
- **Location:** `crates/skill-lifecycle/src/lib.rs:1319-1370`, `crates/skill-lifecycle/src/lib.rs:1687-1696`
- **Evidence:**
  1. `staging_dir` is created at line 1319 **before** `with_exclusive_lock` (line 1354). If `with_exclusive_lock` returns `Err(LockTimeout)` (line 428), or `recover_pending_transactions_unlocked()` (line 1355) or `load_ledger_unlocked()` (line 1358) returns `Err`, the `?` at line 1699 returns without removing `staging_dir`. Only lines 1365, 1384, 1390, and 1398 clean up `staging_dir`.
  2. At lines 1687–1696, after `save_ledger_unlocked` succeeds, `remove_dir_all(&backup_dir)` failure only logs `eprintln!("Warning: ...")` (lines 1688–1694), and execution continues to `let _ = std::fs::remove_file(self.tx_intent_path());` (line 1696). If `remove_dir_all(&backup_dir)` fails and `remove_file` succeeds, `.backup.<tx_id>` is orphaned permanently with no journal entry to clean it up.
  3. Line 1685 ignores errors from `write_tx_intent_unlocked(&committed_tx)` (`let _ = ...`).
- **Recommended Fix:**
  - Use a scope guard (or clean up `staging_dir` on any `Err` from `with_exclusive_lock`) in `install_skill_impl`.
  - Only delete `tx_intent_path()` at line 1696 if `backup_dir` cleanup succeeded (or if `!backup_dir.exists()`), leaving the `Committed` journal on disk so `recover()` can finish cleaning up `backup_dir`.

### [P2] `exists()` / `is_dir()` / `is_file()` vs `symlink_metadata()` inconsistencies
- **Location:**
  - `crates/skill-lifecycle/src/lib.rs:507, 534, 582, 585, 594, 595, 600, 603, 638, 733, 823, 1292, 1306, 1372, 1389, 1418, 1423, 1443, 1445, 1588, 1613, 1615, 1687`
  - `crates/skill-registry/src/lib.rs:115` (`compute_directory_sha256`)
- **Evidence:**
  - **Broken symlinks:** `.exists()` returns `false` for broken symlinks. At lines 1292, 1306, and 1372, a broken symlink at `dest_abs_dir` is treated as absent, bypassing the untracked-overwrite guard and causing `rename(&staging_dir, &dest_abs_dir)` to fail. At lines 507 and 638, a broken symlink at `.skill-router-tx.json` or `.installed-skills.json` is treated as missing.
  - **Valid symlinks:** `verify_skills_unlocked` (line 823) uses `!skill_dir.is_dir() || !skill_md.is_file()`, and `compute_directory_sha256` (`crates/skill-registry/src/lib.rs:115`) uses `if !dir.is_dir()`. Both follow a top-level symlink at `skill_dir`, unlike `recover_pending_transactions_unlocked` (lines 548–557), which properly uses `symlink_metadata(&dest_dir)` and `!meta.file_type().is_dir()`.
  - **Regular file at `dest_dir` during `recover()`:** At lines 595 and 600, `dest_dir.exists()` is `true` for a regular file, causing `std::fs::remove_dir_all(&dest_dir)` to fail with `ENOTDIR`/`NotADirectory` instead of removing the file or quarantining it.
- **Recommended Fix:**
  Replace `.exists()` / `.is_dir()` on `dest_dir`, `tx_path`, `ledger_path`, `backup_dir`, and `staging_dir` with `std::fs::symlink_metadata()` checks, explicitly handling symlinks (reject/quarantine) and regular files (`remove_file` vs `remove_dir_all`). Also check `symlink_metadata(dir)` at the entry of `compute_directory_sha256`.

### [P2] Unchecked quarantine rename in `Committed` recovery
- **Location:** `crates/skill-lifecycle/src/lib.rs:566-581`
- **Evidence:**
  ```rust
  let quarantine = self
      .root_dir
      .join(".agents")
      .join("skills")
      .join(format!(".quarantine.{}", tx.tx_id));
  let _ = std::fs::rename(&dest_dir, &quarantine);
  ```
  If `quarantine` already exists (for example, when `recover()` is invoked a second time on a tampered destination, or on Windows where `rename` fails if the target directory exists even when empty), `rename` fails silently, `dest_dir` remains in place, and the returned error still claims `quarantined at '...'`.
- **Recommended Fix:**
  Use a unique quarantine suffix (e.g., timestamp/UUID if `.quarantine.<tx_id>` already exists) and propagate or include any rename failure in the `TamperDetected` error message.

### [P2] Path validation gaps: unvalidated `InstalledSkill.installation_path` and `skill_name == "."`
- **Location:** `crates/skill-lifecycle/src/lib.rs:732, 821, 954-961, 1023-1038`
- **Evidence:**
  - `validate_relative_skill_path` (lines 245–307) thoroughly blocks `..`, `\`, `/`, null/control chars, Windows drive prefixes, and blocked binary extensions, and `recover_pending_transactions_unlocked` validates `tx.*_rel_dir` (lines 526–528).
  - However, `record_installation` (line 732) and `verify_skills_unlocked` (line 821) call `self.root_dir.join(&existing.installation_path)` / `self.root_dir.join(&skill.installation_path)` directly without validating `installation_path` from `.installed-skills.json`. A tampered ledger with `"installationPath": "../../etc"` traverses outside `root_dir`.
  - In `install_skill_impl`, if `options.repo = "owner/."` and `exact_dir = "."`, `skill_name` becomes `"."` (line 1024). Line 1033 only checks `skill_name.contains("..") || skill_name.contains('/') || skill_name.contains('\\')`, so `skill_name == "."` passes and `dest_rel_dir` becomes `".agents/skills/."`, targeting `.agents/skills` itself.
- **Recommended Fix:**
  Validate `installation_path` via `validate_relative_skill_path` in `record_installation` and `verify_skills_unlocked`, and validate `skill_name` is non-empty, not `"."`, and free of control characters / drive prefixes.

### [P2] Uncovered `FailStage`s and crash-window test gaps
- **Location:** `crates/skill-lifecycle/src/lib.rs:185-192, 1389-1477, 1681-1696`, `crates/skill-lifecycle/tests/m1_durability_tests.rs:99-247`
- **Evidence:**
  1. **Uncovered `FailStage` / failure branches in `lib.rs`:**
     - `FilesystemReplace` when `had_existing_dir == false` (fresh install).
     - `FilesystemReplaceJournalCleanupFailed` (lines 1456–1477: `RolledBack` write or delete failure after `FilesystemReplace`).
     - `BackupExisting` failure (lines 1389–1405).
     - Post-commit `Committed` journal write failure and `backup_dir` cleanup failure (lines 1681–1696).
     - Mid-recovery crash inside `recover_pending_transactions_unlocked` (e.g., crash between `remove_dir_all(&dest_dir)` at line 596 and `rename(&backup_dir, &dest_dir)` at line 598).
  2. **Crash-point matrix vs child-process `kill()`:**
     - `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md:66` specifies: *"Terminate a child process at every crash point above; restart and assert invariants."*
     - `m1_durability_tests.rs` only tests `kill()` while holding the advisory lock (`test_m1_lock_contention_timeout_and_process_kill_recovery`, lines 99–163). `test_m1_crash_recovery_prepared_and_committed_and_idempotent` (lines 166–247) and `test_m1_committed_recovery_rejects_missing_and_non_dir_and_hash_mismatch_preserving_backup` (lines 250–325) synthesize `.skill-router-tx.json` in-process rather than killing a child process mid-transaction.
- **Recommended Fix:**
  Add `FailStage` variants/tests for `FilesystemReplace` (fresh install + journal cleanup failure) and post-commit `backup_dir` cleanup failure, and add child-process `kill()` tests at `Prepared` (pre-replace and post-replace) and `Committed` crash points.

### [P3] Windows vs Unix rename, parent-dir sync, and lock-file nuances
- **Location:** `crates/skill-lifecycle/src/lib.rs:377-403, 451-456`
- **Evidence:**
  1. `sync_parent_dir` (lines 391–403) is `#[cfg(unix)]`-only and a documented no-op on Windows (`LIFECYCLE_FAILURE_MODEL.md:8`).
  2. On Windows, `std::fs::rename` on directories fails if the destination directory already exists (even if empty) or if any handle is open inside the source directory (e.g., AV/indexer), making the `remove_dir_all` + `rename` sequence in `recover()` and `FilesystemReplace` more sensitive to transient file locks.
  3. `with_shared_lock` (lines 451–456) opens `.installed-skills.json.lock` with `.read(true).write(true).create(true)`, requiring write permissions on the ledger directory even for read-only `load_ledger`, `list_skills`, and `verify_skills`.
  4. `tx_intent_path()` is anchored to `self.root_dir` (line 388) while `lock_file_path()` is anchored to `self.ledger_path` (lines 377–385); if two trackers share `root_dir` with different `ledger_path`s, they use separate lock files but the same `.skill-router-tx.json`.

---

## 4. Audit Area Summary

| Audit Area | Status | Notes |
|---|---|---|
| Prepared/Committed/RolledBack recovery | **Partial Pass (P1/P2)** | `RolledBack` and `Committed` hash verification work well; `committed_in_ledger` breaks on same-hash reinstall (P1); quarantine rename unchecked (P2) |
| Backup restoration | **Broken in Test Hook (P0)** | Production `recover()` restores backup idempotently; `d5a3a3ed` `FilesystemReplaceBackupRestore` hook never triggers `replace_res` failure (P0) |
| Staging cleanup | **Partial Pass (P2)** | Cleaned on normal paths and `RolledBack`; leaked if `with_exclusive_lock`/`recover`/`load_ledger` fails in Stage 8 (P2) |
| Journal persistence & deletion | **Partial Pass (P2)** | Atomic temp+fsync+rename write; post-commit `remove_file` can orphan `.backup.*` if `remove_dir_all(&backup_dir)` fails (P2) |
| Crash windows | **Partial Pass (P2)** | Covered for `Prepared`/`Committed`/`RolledBack` via unit tests; missing fresh-install replace failure, post-commit backup cleanup failure, and real child-process `kill()` crash tests |
| Concurrent installations | **Partial Pass (P1)** | `fd-lock` serializes Stage 8, `record_installation`, and `remove_skill` across processes (`m0_concurrency_repro.rs`, `m1_durability_tests.rs`); Stage 8 TOCTOU check omits `dest_abs_dir` (P1) |
| Ledger consistency | **Pass (with P2/P3)** | Atomic save + `CorruptedLedger` backup; `remove_skill` intentionally only updates ledger; `installation_path` not re-validated on load (P2) |
| Symlink / `exists()` vs `symlink_metadata()` | **Gap (P2)** | `Committed` recovery uses `symlink_metadata` (good); `install_skill_impl`, `recover()` pre-commit, `verify_skills`, and `compute_directory_sha256` use `exists()`/`is_dir()` (P2) |
| Path traversal | **Partial Pass (P2)** | `validate_relative_skill_path` is strong; `installation_path` from ledger and `skill_name == "."` need validation (P2) |
| Windows vs Unix rename semantics | **Documented (P3)** | `sync_parent_dir` is Unix-only and documented in `LIFECYCLE_FAILURE_MODEL.md:8`; Windows directory rename constraints affect quarantine/recovery retries |

---

## 5. Prioritized Remediation Plan

1. **[P0]** Fix `crates/skill-lifecycle/src/lib.rs:1408` to match `FailStage::FilesystemReplace | FailStage::FilesystemReplaceBackupRestore` and re-run `cargo test -p skill-lifecycle` across Ubuntu, Windows, and macOS CI.
2. **[P1]** Add a transaction nonce/`tx_id` check (or avoid `committed_in_ledger` ambiguity) so crashed same-hash reinstalls roll back to `backup_dir` instead of failing with `TamperDetected`.
3. **[P1]** Re-validate `dest_abs_dir` (untracked directory / local modification) inside Stage 8's `with_exclusive_lock` when `!options.force`.
4. **[P2]** Clean up `staging_dir` on all Stage 8 lock/recovery errors, preserve `Committed` journal if `backup_dir` cleanup fails, validate `installation_path` and `skill_name == "."`, replace `exists()`/`is_dir()` with `symlink_metadata()` checks, and make quarantine naming collision-safe.
5. **[P2]** Add tests for uncovered `FailStage`s and child-process `kill()` crash points.
