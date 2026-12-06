# Launch Acceptance Matrix (`1.0.0-rc.1`)

| Gate | Required Result | Actual Status | Evidence |
| :--- | :--- | :--- | :--- |
| Rust formatting | PASS | **PASS** | `cargo fmt --all -- --check` (local + CI `47663411664`) |
| Workspace compilation | PASS | **PASS** | `cargo check --workspace --all-targets --locked` |
| Clippy | PASS, zero warnings | **PASS** | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` (Linux/macOS/Windows) |
| Documentation build | PASS | **PASS** | `cargo doc --workspace --no-deps --locked` (CI + local) |
| Rust tests | PASS | **PASS** | `136 passed, 0 failed` locally (`1` ignored live ONNX); full matrix + `linux-strict-offline-onnx` PASS in CI `47663411664` |
| Node.js validation | PASS | **PASS** | `verify:router` (`3241` skills), `test:router` (`7/7`), `parity-harness.mjs` (`7/7`) |
| Legacy compatibility | PASS | **PASS** | `test:legacy-archive` (`33/33`, Node 20 & 22) |
| Python annotation validation | PASS | **PASS** | `validate_package.py` (`v1.3.0`, 96 queries, 532 pairs, 0 leaks), `test_annotation_pipeline.py` (`17/17`) |
| Security audit | PASS | **PASS** | `cargo-audit` (`0` vulnerabilities after `rusqlite 0.41.1` / `libsqlite3-sys 0.39.1` upgrade in `47663411664`) |
| Dependency license audit | PASS | **PASS** | `cargo-deny` (`bans ok, licenses ok, sources ok` in `47663411664`; `deny.toml` documents 2 `unmaintained` advisories) |
| Linux binary | Build + smoke PASS | **PASS** | `47663412575` (`x86_64-unknown-linux-gnu`) |
| macOS ARM64 binary | Build + compatible runtime PASS | **PASS** | `47663412575` (`aarch64-apple-darwin` on `macos-latest` arm64) |
| macOS x86_64 binary | Build + smoke PASS | **PASS** | `47663412575` (`x86_64-apple-darwin`) |
| Windows binary | Build + smoke PASS | **PASS** | `47663412575` (`x86_64-pc-windows-msvc`) + local archive smoke test |
| Archive integrity | PASS | **PASS** | `tar -tvzf` / `Expand-Archive` verified in `47663412575` & locally |
| SHA-256 verification | PASS | **PASS** | `sha256sum -c SHA256SUMS.txt` in `47663412575` + local `Get-FileHash` match |
| Installation verification | PASS | **PASS** | Extracted archive binary `--version` & `sort --json` verified |
| CLI error handling | PASS | **PASS** | `cli_integration` (`12/12`), `--json` errors, exit codes `0`/`1`/`2` |
| Security regression suite | PASS | **PASS** | `skill-security` (`5/5`), `skill-lifecycle` (`44 + 1 + 5`), `skill-activation` (`6/6`) |
| Performance gates | PASS | **PASS** | `RUST-AC-17` Cold-start P95 `0.131ms`, BM25 10k P95 `10.728ms` + CI `47663411664` |
| Documentation consistency | PASS | **PASS** | `README.md`, `AGENTS.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, `CONTRIBUTING.md`, `INSTALLATION_AND_RELEASE_GUIDE.md` |
| Main integration PR | Created and reviewed | **PASS** | Consolidated PR targeting `main` |
| AC-08 external human review | EXCLUDED / DEFERRED | **EXCLUDED / DEFERRED** | Preserved untouched on draft `PR #17` |
