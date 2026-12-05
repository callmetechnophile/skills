# V0.5 CI and Cross-Platform Final Audit

- **Branch:** `feat/v0.5-reliability-resource-efficiency`
- **Audited HEAD:** `a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`
- **Auditor:** Agent 4 (`ci-auditor`)
- **Scope:** `.github/workflows/test.yml`, `Cargo.toml`, `Cargo.lock`, `crates/*/Cargo.toml`, `package.json`, `crates/skill-lifecycle/src/lib.rs`, `crates/router-cli/tests/offline_onnx_integration.rs`, `crates/router-core/benches/router_benchmarks.rs`, and GitHub Actions runs `47546999869`, `47547004767`, and `47545143921`.

---

## Executive Summary

**CI Verdict on HEAD (`a5c7dd79`):** **FAIL (P0 Merge Blocker)**

The latest push (`47546999869`) and pull request (`47547004767`) CI runs fail deterministically across all three OSes (`ubuntu-latest`, `windows-latest`, `macos-latest`) in `Rust Core CI` (`cargo test --workspace`) due to a broken fault-injection test (`tests::test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` in `crates/skill-lifecycle/src/lib.rs`). Because `rust-bench` and `linux-strict-offline-onnx` depend on `rust-ci` (`needs: [rust-ci]`), those downstream gates were skipped on HEAD.

On the last passing run (`47545143921`, commit `3b149ff9`), all required jobs passed, including cross-platform tests, `--features onnx` checks, `RUST-AC-16` parity harness, Node 20/22 legacy archive checks, `RUST-AC-17` benchmarks, and the network-isolated Linux ONNX test. However, several **CI coverage gaps** remain (most notably unexecuted `--ignored` ONNX unit tests in `skill-ranking`, un-gated v0.5 benchmarks, and `clippy` not covering `--features onnx`).

---

## Findings Summary

| ID | Severity | Area | Summary |
|---|---|---|---|
| **CI-01** | **P0** | Cross-Platform Test Suite | `47546999869` & `47547004767` fail on Ubuntu, Windows, and macOS in `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` because `FailStage::FilesystemReplaceBackupRestore` is unreachable when `FilesystemReplace` succeeds. |
| **CI-02** | **P1** | Acceptance Docs vs. HEAD | `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md` marks `V0.5-AC-07` as `PASS` citing stale Run #67 (`47398564514`, `7dd88476`), while HEAD `a5c7dd79` is failing CI. |
| **CI-03** | **P2** | ONNX Feature Test Coverage | `linux-strict-offline-onnx` provisions `ORT_DYLIB_PATH` and `all-MiniLM-L6-v2` but only runs `router-cli`'s `offline_onnx_integration`, never running `cargo test -p skill-ranking --features onnx -- --ignored` (leaving `test_dynamic_seq_len_batch_matches_single_embedding` and `test_invalid_onnx_bytes_rejected_cleanly` unexecuted in CI). |
| **CI-04** | **P2** | Benchmark Gates | `rust-bench` only runs `router_benchmarks --enforce-thresholds`; v0.5 benches (`v05_cold_onnx_baseline`, `v05_retrieval_eval`) have no CI regression gate. |
| **CI-05** | **P2** | Clippy Feature Coverage | `cargo clippy --workspace --all-targets -- -D warnings` runs without `--features onnx`, leaving `#[cfg(feature = "onnx")]` code un-linted by clippy. |
| **CI-06** | **P3** | Dependencies (`fd-lock`) | `fd-lock = "4"` (`4.0.4`) introduces a second `windows-sys` version (`0.59.0` alongside `0.61.2`) in `Cargo.lock`; cross-platform builds pass, minor lockfile/compile overhead. |
| **CI-07** | **P3** | GitHub Actions Runtime | `actions/checkout@v4` and `actions/setup-node@v4` emit Node.js 20 deprecation warnings (forced onto Node.js 24 by runner). |

---

## Detailed Audit

### 1. Why Runs `47546999869` and `47547004767` Failed on Ubuntu, Windows, and macOS (P0)

- **Runs inspected:**
  - `47546999869` (`push` on `feat/v0.5-reliability-resource-efficiency`, HEAD `a5c7dd79`): `Rust Core CI (ubuntu-latest)` (job `145757755264`), `Rust Core CI (windows-latest)` (job `145757755481`), `Rust Core CI (macos-latest)` (job `145757755501`) all failed at step `Cargo Test Workspace`.
  - `47547004767` (`pull_request` on PR #6, HEAD `a5c7dd79`): failed identically on all three OSes.
- **Exact failure output (identical across Ubuntu, Windows, and macOS):**
  - Test: `tests::test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` (`crates/skill-lifecycle/src/lib.rs:3427`)
  - Panic at `crates/skill-lifecycle/src/lib.rs:3446:14`:
    `called Result::unwrap_err() on an Ok value: InstalledSkill { skill_id: "owner/repo:skills/demo", name: "demo", version: "2.0.0", ... }`
  - Summary: `test result: FAILED. 18 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out`
- **Root cause:**
  - In `crates/skill-lifecycle/src/lib.rs:1407-1433`, `replace_res` only injects an error when `hooks.fail_stage == Some(FailStage::FilesystemReplace)` (line 1408).
  - `FailStage::FilesystemReplaceBackupRestore` is checked only *inside* `if let Err(e) = replace_res` (lines 1416, 1425-1426).
  - Because `test_filesystem_replace_backup_restore_failure_preserves_journal_and_recovers` sets `hooks.fail_stage = Some(FailStage::FilesystemReplaceBackupRestore)` (line 3441), `std::fs::rename(&staging_dir, &dest_abs_dir)` at line 1411 succeeds (`Ok(())`), skipping the rollback branch entirely and returning `Ok(InstalledSkill)`.
- **Cascade impact:** Because `Cargo Test Workspace` failed early in `rust-ci`, subsequent steps (`Cargo Clippy`, `Check & Test Optional ONNX Feature`, `Build Rust CLI Binary`, `Run Cross-Engine Differential Parity Harness`) and dependent jobs (`Rust Performance Benchmarks (RUST-AC-17)` and `Linux Strict Network-Isolated Offline ONNX Test`, both gated on `needs: [rust-ci]`) were skipped/cancelled.
- **Recommended fix:** Either trigger `replace_res` failure for both `FailStage::FilesystemReplace` and `FailStage::FilesystemReplaceBackupRestore` at line 1408, or allow `InstallHooks` to specify both a primary failure stage and a rollback failure stage. Also update `V0.5-AC-07` in `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md:16` once HEAD passes CI.

---

### 2. Dependency Additions (`fd-lock`)

- **Manifest & Lockfile:**
  - `crates/skill-lifecycle/Cargo.toml:20` adds `fd-lock = "4"`.
  - `Cargo.lock:340-349` resolves `fd-lock 4.0.4` with platform dependencies `cfg-if`, `rustix` (Unix), and `windows-sys 0.59.0` + `windows-targets 0.52.6` (`Cargo.lock:1928-2006`).
  - Existing workspace crates depend on `windows-sys 0.61.2` (`Cargo.lock:1915-1925`), resulting in two `windows-sys` versions in the dependency graph.
- **Usage:**
  - `crates/skill-lifecycle/src/lib.rs:421` (`with_exclusive_lock` via `fd_lock::RwLock::try_write()`) and `crates/skill-lifecycle/src/lib.rs:457` (`with_shared_lock` via `fd_lock::RwLock::try_read()`), polling every `10ms` until `self.lock_timeout` (10 s).
- **Cross-platform CI status:** In passing run `47545143921`, `skill-lifecycle` compiled and passed all tests on `ubuntu-latest`, `windows-latest`, and `macos-latest`.

---

### 3. Feature Flags (`--features onnx`)

- **Feature wiring:**
  - `crates/skill-ranking/Cargo.toml:10`: `onnx = ["dep:ort"]` with `ort = { version = "2.0.0-rc.10", default-features = false, features = ["std", "load-dynamic"], optional = true }` (resolved in CI to `ort v2.0.0-rc.15` / `ort-sys v2.0.0-rc.15`).
  - `crates/router-core/Cargo.toml:10`: `onnx = ["skill-ranking/onnx"]`.
  - `crates/router-cli/Cargo.toml:10`: `onnx = ["router-core/onnx", "skill-ranking/onnx"]`.
- **CI execution (`.github/workflows/test.yml:42,44-47`):**
  - `rust-ci` runs `cargo test -p skill-ranking --features onnx` and `cargo check -p router-cli --features onnx` on all three OSes.
  - In run `47545143921` (`ubuntu-latest`, job `145752009580`), `cargo test -p skill-ranking --features onnx` reported `9 passed; 0 failed; 2 ignored`.
  - **Gap (P2):** The 2 ignored tests are `embedding_provider::tests::test_dynamic_seq_len_batch_matches_single_embedding` and `embedding_provider::tests::test_invalid_onnx_bytes_rejected_cleanly`.
  - **Gap (P2):** `cargo clippy --workspace --all-targets -- -D warnings` (line 42) does not include `--features onnx`, so ONNX-gated code is not checked by clippy in CI.

---

### 4. Strict Network-Isolated Linux ONNX Test

- **Workflow definition (`.github/workflows/test.yml:116-168`):**
  - Job `linux-strict-offline-onnx` (`ubuntu-latest`, `needs: [rust-ci]`) provisions `onnxruntime==1.24.4` in `.ort-venv`, downloads and SHA-256-verifies `all-MiniLM-L6-v2` (`model.onnx` and `vocab.txt` at revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`), installs the model via `skill-router model-install`, pre-compiles `crates/router-cli/tests/offline_onnx_integration.rs`, and runs it inside an isolated network namespace (`unshare -r -n` or `sudo ip netns exec sr_offline_ci`) after asserting `curl https://huggingface.co` fails.
- **Last passing run (`47545143921`, job `145752942122`):**
  - Used `sudo ip netns` isolation.
  - Non-ignored run (`test_offline_missing_and_corrupt_model_fallback_is_honest`): `1 passed; 0 failed; 1 ignored`.
  - Ignored run (`test_live_offline_onnx_inference_and_determinism`): `1 passed; 0 failed; 1 filtered out`.
- **Coverage gap (P2):** Because `ORT_DYLIB_PATH` and the pinned `all-MiniLM-L6-v2` model are already staged in this job, `cargo test -p skill-ranking --features onnx -- --ignored` could and should also run here inside the isolated namespace so M2's `test_dynamic_seq_len_batch_matches_single_embedding` is actually verified in CI. Additionally, live ORT execution is only tested on Linux, not Windows or macOS.

---

### 5. Node 20 and Node 22 Legacy Checks

- **Workflow & scripts:**
  - `package.json:8`: `"test:legacy-archive": "node --test tests/legacy-v0.2-reference/tests/**/*.test.mjs"`, `"engines": { "node": ">=20" }`.
  - `.github/workflows/test.yml:74-100`: `legacy-archive-check` matrix `[20, 22]` on `ubuntu-latest` runs `npm run test:legacy-archive` and validates `catalog/manifest.json` contains `schema_version`.
  - Note: `rust-ci` also sets up Node 20 on all 3 OSes (`.github/workflows/test.yml:27-30`) to run `scripts/parity-harness.mjs` (`RUST-AC-16`, `7/7 PASSED` in run `47545143921`).
- **Status across `47546999869`, `47547004767`, and `47545143921`:**
  - Both Node 20 and Node 22 jobs **passed** in all three runs (`# tests 28`, `# pass 28`, `# fail 0`, `Manifest valid.`).
- **Runner deprecation warning (P3):** GitHub Actions warns that `actions/checkout@v4` and `actions/setup-node@v4` target Node.js 20 and are forced onto Node.js 24.

---

### 6. Performance Benchmark Gates

- **Workflow & implementation:**
  - `.github/workflows/test.yml:60-72`: `rust-bench` (`ubuntu-latest`, `needs: [rust-ci]`) runs `cargo bench -p router-core --bench router_benchmarks -- --enforce-thresholds`.
  - `crates/router-core/benches/router_benchmarks.rs:16-17,371-373` enforces:
    - Cold-start P95 < `20.0 ms`
    - BM25 10k P95 < `50.0 ms`
- **Last passing run (`47545143921`, job `145752942177`):**
  - Cold-start (100 samples): `P50=0.007ms`, `P95=0.007ms`, `P99=0.019ms` -> **PASS**
  - BM25 10k (100 samples): `P50=1.469ms`, `P95=1.853ms`, `P99=2.113ms` -> **PASS**
- **Gap (P2):** `crates/router-core/Cargo.toml:47-53` adds `v05_cold_onnx_baseline` and `v05_retrieval_eval`, but neither benchmark is executed or threshold-gated in `.github/workflows/test.yml`.
