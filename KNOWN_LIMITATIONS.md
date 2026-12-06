# Known Limitations (`1.0.0-rc.1`)

1. **External Human Acceptance (`V0.5-AC-08`):** Independent Reviewer #2 blinded annotation is **DEFERRED** (`PR #17` remains draft). No external human review evidence is claimed or fabricated.
2. **Static Security Scanning Scope:** `TrustScanner` uses bounded regex rules and is not a substitute for sandboxing or dynamic malware analysis. Multi-line/whitespace-padded payloads beyond regex bounds (`>120` chars) are documented as out-of-scope for static regexes.
3. **Platform Filesystem Boundaries:** `sync_parent_dir` is a Unix-only `fsync` (`#[cfg(unix)]`) and a no-op on Windows. Full hardware power-loss atomicity across arbitrary OS directory renames and JSON ledger files is not claimed.
4. **Advisory File Locks:** `fd_lock` coordinates concurrent `skill-router` processes, not arbitrary external processes modifying `.installed-skills.json` directly.
5. **ONNX Runtime & Model Distribution:** `--features onnx` requires user-supplied `ORT_DYLIB_PATH` and verified local model files; when absent or invalid, the router deterministically falls back to BM25 (`fallback_used = true`).
6. **`crates.io` Publication:** Deferred because 7 internal crates have `publish = false` and `skill-ranking` carries prerelease `ort = "2.0.0-rc.10"`.
7. **Evaluation Calibration Dataset:** V0.6 calibration/abstention evidence uses 3 negative queries per split in the V0.5 dataset and is not claimed as generalized statistical probability calibration.
8. **Release Target Coverage:** `aarch64-unknown-linux-gnu` is not in the `.github/workflows/release.yml` build matrix.
