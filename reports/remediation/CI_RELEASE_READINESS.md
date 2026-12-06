# CI, Supply Chain & Release Readiness

## CI & Packaging Status
- **Workflows:** `.github/workflows/test.yml` (`ubuntu-latest`, `macos-latest`, `windows-latest`, Node 20/22, `RUST-AC-17`, `linux-strict-offline-onnx`) and `.github/workflows/release.yml` (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`).
- **Hardening Applied (`CI-01`):**
  - Added top-level `permissions: contents: read` to `.github/workflows/test.yml`.
  - Added binary smoke tests (`--version`, `--help`) to `.github/workflows/release.yml` before archiving.
  - Added `Run V0.6 Full-Corpus Offline ONNX Confidence & Abstention Evaluation` to `linux-strict-offline-onnx`.
- **Metadata Consistency (`DOC-01`):**
  - Workspace version `0.5.0-rc.1`, `edition = "2021"`, `license = "Apache-2.0"`, `rust-version = "1.88"` consistent across all 13 crates.
  - Fixed `README.md` `ort` version (`2.0.0-rc.10`) and `User-Agent` (`env!("CARGO_PKG_VERSION")`).

## Remaining Supply-Chain & Release Gaps
- GitHub Actions in `test.yml` and `release.yml` still reference version tags (`@v4`, `@stable`, `@v2`) rather than 40-char commit SHAs.
- `cargo-audit` and `cargo-deny` are not installed locally and are not yet run in CI.
- `aarch64-unknown-linux-gnu` is not built or tested in CI.
- **Release Gate:** `v0.5.0` **NOT READY** while `V0.5-AC-08` remains `NOT VERIFIED`.
