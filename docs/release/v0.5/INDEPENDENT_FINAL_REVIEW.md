# V0.5 Independent Release Review (Initial Pass)

- **Reviewer:** Agent 5 — Independent Release Reviewer (`release-reviewer`)
- **Branch:** `feat/v0.5-reliability-resource-efficiency`
- **Inspected HEAD:** `a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`
- **Base (`origin/main`):** `c1ba5f828b4a83c36623d5bad91cce2a79b1998f`
- **PR:** [#6 — `feat(v0.5): lifecycle durability and bounded retrieval resources`](https://github.com/callmetechnophile/skills/pull/6)
- **Release Verdict:** **HOLD / NO-GO FOR MERGE** (1 P0 test/CI blocker + release-doc reconciliation required before merge; `V0.5-AC-08` remains `NOT VERIFIED`)

---

## 1. Executive Summary

The V0.5 engineering scope (M0–M3) is well-bounded with no unrequested product surface or scope creep. Cross-process lifecycle locking (`fd-lock`), transaction recovery (`.skill-router-tx.json`), bounded cold ONNX indexing (`DEFAULT_INDEX_BATCH_SIZE = 16`, dynamic sequence padding, streaming SQLite upserts), and the 96-query retrieval evaluation (`real_queries_v3.json`) are backed by machine-readable artifacts. Furthermore, `V0.5-AC-08` (independent blinded human annotation) is honestly disclosed as `NOT VERIFIED` across all release documents and PR #6.

However, **the branch cannot be merged at HEAD `a5c7dd79`** due to a **P0 test/CI failure** introduced in commit `d5a3a3ed` and still present at `a5c7dd79`, plus **stale CI/progress claims** across the release documentation.

---

## 2. Merge Blockers & Findings

### [P0] Broken CI & Failing Regression Test on HEAD `a5c7dd79`
- **Evidence (Remote CI):** Both GitHub Actions runs on HEAD `a5c7dd79` failed in `Cargo Test Workspace` across all three platforms (`ubuntu-latest`, `windows-latest`, `macos-latest`):
  - Push run [`47546999869`](https://github.com/callmetechnophile/skills/actions/runs/47546999869): `Rust Core CI` failed on Ubuntu, Windows, and macOS (blocking `Cargo Clippy`, `Check & Test Optional ONNX Feature`, `Run Cross-Engine Differential Parity Harness`, `Rust Performance Benchmarks`, and `Linux Strict Network-Isolated Offline ONNX Test`).
  - Pull request run [`47547004767`](https://github.com/callmetechnophile/skills/actions/runs/47547004767): same failures across Ubuntu, Windows, and macOS.
- **Evidence (Local Reproduction):** `cargo +stable-x86_64-pc-windows-gnu test --workspace --no-fail-fast` passed all other crates (`skill-lifecycle` 18/19, `m0_concurrency_repro` 1/1, `m1_durability_tests` 4/4, `router-core` 6/6, `skill-ranking` 9/9, `router-cli` 5/5 + 1/1 offline ONNX, etc.), but failed:
  - `skill-lifecycle::tests::test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` panicked at `crates/skill-lifecycle/src/lib.rs:3446` (`called Result::unwrap_err() on an Ok value`).
- **Root Cause:** In `crates/skill-lifecycle/src/lib.rs` (lines 1408–1412), `install_skill_with_hooks` only injects a `FilesystemReplace` error when `hooks.fail_stage == Some(FailStage::FilesystemReplace)`. When the test sets `hooks.fail_stage = Some(FailStage::FilesystemReplaceBackupRestore)` (line 3441), `replace_res` executes `std::fs::rename(&staging_dir, &dest_abs_dir)` and **succeeds**, bypassing the `if let Err(e) = replace_res` rollback block where `FailStage::FilesystemReplaceBackupRestore` is checked (lines 1425–1426).
- **Required Fix:** Match `Some(FailStage::FilesystemReplace) | Some(FailStage::FilesystemReplaceBackupRestore)` at line 1408 (consistent with how `LedgerCommit` matches `RollbackDestRemove | RollbackBackupRestore | RollbackJournalDelete` at lines 1541–1547), and re-run full local + cross-platform CI on the new HEAD.

### [P1] Stale CI Pass Claims & Incomplete Progress Ledger
- **Files:**
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md` (`V0.5-AC-07`: `PASS`, citing Run #67 / `47398564514` at `7dd884763da3dac148657734945085d5f46e15c8`)
  - `docs/architecture/V0.5_ENGINEERING_PLAN.md` (lines 3, 64–66, 90: states cross-platform CI passed on `7dd88476`)
  - `docs/release/v0.5/PROGRESS.md` (Iteration 5 cites `7dd88476`; stops at Iteration 8 / `8bb9fed1`, omitting commits `3b149ff9`, `d5a3a3ed`, and `a5c7dd79`)
  - PR #6 body (`Current-head CI: Run #47546999869 — queued at the time of this update`, whereas `47546999869` has since completed with `failure`)
- **Issue:** Five commits (`6f5272e6`, `8bb9fed1`, `3b149ff9`, `d5a3a3ed`, `a5c7dd79`) landed after `7dd88476`, and current HEAD `a5c7dd79` is failing CI. `V0.5-AC-07` cannot be marked `PASS` for the branch until current-head CI passes.
- **Required Fix:** After fixing the P0 test failure and obtaining a green cross-platform CI run on the final commit, update `V0.5_ACCEPTANCE_CRITERIA.md`, `V0.5_ENGINEERING_PLAN.md`, `PROGRESS.md`, and PR #6 to reference the passing final-head CI run.

### [P2] Documentation Contradiction in `benchmarks/v0.5/review_protocol.md`
- **File:** `benchmarks/v0.5/review_protocol.md` (line 9)
- **Issue:** States `including 4 negative/no-relevant-skill queries: t41, t42, t60, e21, e22, e36 — 3 in tune, 3 in eval`. Listing `3` in `tune` + `3` in `eval` equals **6** negative queries, not 4.
- **Independent Verification:** Checked `benchmarks/v0.5/real_queries_v3.json` directly: `96` total queries (`60` `tune`, `36` `eval`), `6` negative queries (`relevant` empty), `SHA-256: 57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`). Note that `docs/release/v0.5/evidence/m3-retrieval-eval.md` (lines 8, 45) and `m3-retrieval-eval.json` (lines 18–19) correctly state `3` negative in `tune` and `3` negative in `eval` (`6` total).
- **Required Fix:** Change `4 negative/no-relevant-skill queries` to `6 negative/no-relevant-skill queries` in `benchmarks/v0.5/review_protocol.md`.

---

## 3. Acceptance Criteria Verification

| ID | Claimed Status | Independent Assessment | Notes |
|---|---|---|---|
| **V0.5-AC-01** | `PASS` | **PASS** | `m0_concurrency_repro.rs` and `m0-cold-onnx-baseline.json` (`1,114.54 MB` peak RSS, `7.60 texts/s`) verified. |
| **V0.5-AC-02** | `PASS` | **PASS** | `fd-lock` advisory locking (`10 s` default timeout) and 4-process concurrency test (`m0_concurrency_repro`) pass. |
| **V0.5-AC-03** | `PASS` | **FAIL at HEAD** (fix needed) | `m1_durability_tests` (4/4) pass, but `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` fails at HEAD `a5c7dd79`. |
| **V0.5-AC-04** | `PASS` | **PASS** | `verify_skills` shared lock + lock-timeout test pass; cross-platform CI needs re-verification on final HEAD. |
| **V0.5-AC-05** | `PASS` | **PASS** | `m2-cold-onnx-bounded.json` records `224.97 MB` peak RSS (`<= 512 MB`), `40.82 texts/s`; `DEFAULT_INDEX_BATCH_SIZE = 16` + dynamic `seq_len` verified in diff. |
| **V0.5-AC-06** | `PASS` | **PASS (with P2 doc fix)** | `real_queries_v3.json` SHA-256 (`57d0e7f9...`) and `96` (`60`/`36`, `6` negative) verified; `review_protocol.md` line 9 typo (`4` vs `6`) should be fixed. |
| **V0.5-AC-07** | `PASS` | **FAIL at HEAD** | Local `fmt` and `clippy --all-targets --all-features -D warnings` pass; `npm run test:legacy-archive` (`33/33`) passes; workspace tests fail (`1/19` in `skill-lifecycle`) and remote CI runs `47546999869` / `47547004767` failed. |
| **V0.5-AC-08** | `NOT VERIFIED` | **NOT VERIFIED (accurate)** | Honestly disclosed across `V0.5_ACCEPTANCE_CRITERIA.md`, `V0.5_ENGINEERING_PLAN.md`, `README.md`, `review_protocol.md`, `m3-retrieval-eval.md`, and PR #6. |

---

## 4. Scope Creep & Quality Check

- **Scope Creep:** None observed. `git diff --stat origin/main...HEAD` touches 25 files (`Cargo.lock`, `README.md`, `benchmarks/v0.5/*`, `crates/router-core/*`, `crates/skill-lifecycle/*`, `crates/skill-ranking/*`, `docs/architecture/V0.5_ENGINEERING_PLAN.md`, `docs/release/v0.5/*`). No TUI, web server, auto-download, or unrequested runtime features were added.
- **Local Checks Executed on HEAD `a5c7dd79`:**
  - `cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check`: **PASS**
  - `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
  - `npm run test:legacy-archive`: **PASS** (`33/33`)
  - `cargo +stable-x86_64-pc-windows-gnu test --workspace --no-fail-fast`: **FAIL** (`skill-lifecycle::tests::test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` failed; all other workspace tests passed)

---

## 5. Remediation Checklist for Final Sign-Off

1. Fix `FailStage::FilesystemReplaceBackupRestore` handling in `crates/skill-lifecycle/src/lib.rs` (line 1408) so `replace_res` fails as intended by the test.
2. Fix the `4` -> `6` negative-query count typo in `benchmarks/v0.5/review_protocol.md` (line 9).
3. Run full local quality gates and obtain a green GitHub Actions CI run on the final commit across Ubuntu, Windows, macOS, Node 20/22, performance benchmarks, and Linux strict network-isolated offline ONNX.
4. Reconcile `docs/release/v0.5/PROGRESS.md`, `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`, `docs/architecture/V0.5_ENGINEERING_PLAN.md`, and PR #6 to reference the final commit and passing CI run, keeping `V0.5-AC-08` as `NOT VERIFIED`.
