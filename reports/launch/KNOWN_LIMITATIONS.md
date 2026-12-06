# Known Limitations (`1.0.0-rc.1`)

1. **External Human Acceptance (`V0.5-AC-08`):** Explicitly **EXCLUDED / DEFERRED** (draft `PR #17` preserved untouched).
2. **Static Security Scanning:** `TrustScanner` uses bounded regex rules and is not an execution sandbox or complete malware detector.
3. **Platform Filesystem Atomicity:** `sync_parent_dir` is Unix-only (`#[cfg(unix)]`); full hardware power-loss atomicity on Windows directory renames/JSON ledgers is not claimed.
4. **Advisory Locks:** `fd_lock` coordinates `skill-router` processes only.
5. **ONNX Runtime Distribution:** `--features onnx` requires user-supplied `ORT_DYLIB_PATH` and verified local model files; otherwise deterministic BM25 fallback is used.
6. **`crates.io` Publication:** Deferred due to 7 `publish = false` internal crates and prerelease `ort = "2.0.0-rc.10"`.
7. **Evaluation Calibration Sample:** V0.6 calibration evidence includes 3 negative queries per split in the V0.5 dataset and is not claimed as generalized statistical probability.
8. **Unsupported Binary Target:** `aarch64-unknown-linux-gnu` is not in the `.github/workflows/release.yml` build matrix.
9. **Unmaintained Informational Advisories:** `chrono` (`RUSTSEC-2026-0543`) and `unsafe-libyaml` (`RUSTSEC-2024-0449` via `serde_yaml 0.9`) have no security vulnerabilities and are accepted in `deny.toml` for post-V1 migration.
