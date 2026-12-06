# Final Release Report — `skill-router` (`1.0.0-rc.1`)

## 1. Branch & Merge Summary
- **Initial `main` SHA (local):** `fc0ef269bbea46be211de589f01a04489dd6a051`
- **Fetched `origin/main` SHA (pre-merge):** `5a0d681fafd79d4319419bbb306b78b337795b95`
- **Feature merge commit on `main`:** `a04f054aea203e887c2cfd76787ab067d9b8cb26` (`Merge feat/dual-native-distribution: Rust skill-router crates.io readiness and runtime cleanup`)
- **Pull request URL:** `NOT APPLICABLE` (direct reviewed merge from `feat/dual-native-distribution` `4c629088` after Agent F `APPROVED_FOR_MAIN_MERGE`)

## 2. Release Gates
| Gate | Requirement | Status | Evidence |
| :--- | :--- | :--- | :--- |
| G1 | Latest `main` and feature branches audited | **PASS** | [repository-audit.md](repository-audit.md) |
| G2 | Dual-native feature reconciled and merged | **PASS** | `da0d1ac5` + `a04f054aea203e887c2cfd76787ab067d9b8cb26` |
| G3 | Rust is the authoritative runtime | **PASS** | Single 13-crate Rust engine (`skill-router`) |
| G4 | Redundant runtime cleanup completed | **PASS** | `2f783aeb` (`node/` & `scripts/conformance.mjs` removed) |
| G5 | Required community and automation assets preserved | **PASS** | `verify:router`, `test:router`, `test:legacy-archive`, Python & `skills/` intact |
| G6 | Cargo manifests and package identities validated | **PASS** | [rust-manifest-audit.md](rust-manifest-audit.md) |
| G7 | Internal dependency graph resolved | **PASS** | `13` crates in topological order (`scripts/publish-crates.mjs`) |
| G8 | Formatting, compilation, tests, clippy and docs pass | **PASS** | All checks exited `0` on Windows `stable-x86_64-pc-windows-gnu` |
| G9 | All intended packages pass packaging dry-runs | **PASS** | `cargo package --workspace --locked` verified all 13 `.crate`s |
| G10 | Security and supply-chain review passes | **PASS** | Non-shell launcher, `--authorize`, ledger/symlink guards; no secrets committed |
| G11 | Independent release review passes | **PASS** | [independent-review.md](independent-review.md) (`APPROVED_FOR_MAIN_MERGE`) |
| G12 | `crates.io` publication completed | **BLOCKED** | Local `credentials.toml`, `credentials`, and `CARGO_REGISTRY_TOKEN` are `False` |
| G13 | Clean external consumer test against live `crates.io` | **BLOCKED** | Depends on G12 (`skill-router` not yet uploaded to `crates.io`) |
| G14 | Documentation and release report completed | **PASS** | `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, `CRATES_IO_ARCHITECTURE.md`, `reports/release/*` |

## 3. Language Cleanup Summary
- **Files Removed (`2f783aeb`):** `node/**` (21 files), `scripts/conformance.mjs`, `node-dual-native` CI job in `.github/workflows/test.yml`, `node/*` rules in `.gitignore`.
- **Files Retained Intentionally:** `crates/**`, `spec/**`, `scripts/router-index.mjs`, `scripts/router-index.test.mjs`, `scripts/parity-harness.mjs`, `scripts/publish-crates.mjs`, `tests/legacy-v0.2-reference/**`, `benchmarks/v0.5/annotation_package/*.py`, `skills/**`.

## 4. Cargo Package Inventory & Publication Order
All 13 names verified `HTTP 404` (available) on `crates.io`; version `1.0.0-rc.1`:
1. `skill-router-task-intelligence` (`crates/task-intelligence`)
2. `skill-router-skill-registry` (`crates/skill-registry`)
3. `skill-router-runtime-adapters` (`crates/runtime-adapters`)
4. `skill-router-issue-analyzer` (`crates/issue-analyzer`)
5. `skill-router-skill-discovery` (`crates/skill-discovery`)
6. `skill-router-skill-ranking` (`crates/skill-ranking`, optional `onnx` -> `ort = "2.0.0-rc.10"`)
7. `skill-router-skill-security` (`crates/skill-security`)
8. `skill-router-skill-activation` (`crates/skill-activation`)
9. `skill-router-agent-orchestrator` (`crates/agent-orchestrator`)
10. `skill-router-skill-lifecycle` (`crates/skill-lifecycle`)
11. `skill-router-execution-engine` (`crates/execution-engine`)
12. `skill-router-core` (`crates/router-core`)
13. `skill-router` (`crates/router-cli`, `[lib] skill_router`, `[[bin]] skill-router`)

## 5. Test & External Consumer Validation Results
- `cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu check --workspace --all-targets --locked`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets --all-features --locked -- -D warnings`: **PASS**
- `RUSTDOCFLAGS="-D warnings" cargo +stable-x86_64-pc-windows-gnu doc --workspace --no-deps --locked`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu test --workspace --locked` (unit, integration, `3` doctests): **PASS** (`test_live_offline_onnx_inference_and_determinism` ignored without local model/`ORT_DYLIB_PATH`)
- `npm run verify:router` (`3241` skills), `npm run test:router` (`7/7`), `npm run test:legacy-archive` (`33/33`), `node scripts/parity-harness.mjs` (`7/7`): **PASS**
- Extracted `.crate` archive external consumer (`EXTRACTED_CONSUMER_OK:1:...`) & extracted CLI install (`skill-router 1.0.0-rc.1`): **PASS**
- Live `crates.io` external consumer (`cargo add skill-router` / `cargo install skill-router`): **BLOCKED** pending G12

## 6. CI Workflows & Security Audit
- [.github/workflows/test.yml](../../.github/workflows/test.yml): `rust-ci` (ubuntu/macos/windows), `rust-bench`, `supply-chain-audit`, `legacy-archive-check`, `linux-strict-offline-onnx`, `cargo-publish-dry-run`.
- [.github/workflows/publish-crates.yml](../../.github/workflows/publish-crates.yml): Manual `workflow_dispatch` only (`confirm_publish == "PUBLISH"` + `secrets.CARGO_REGISTRY_TOKEN`).
- Local `cargo-audit` / `cargo-deny`: **BLOCKED** locally (tools not installed; executed in GitHub Actions `supply-chain-audit`).

## 7. Known Limitations & Outstanding Issues
- `V0.5-AC-08` independent human annotation review remains deferred (draft PR `#17`).
- Live `crates.io` URLs (`https://crates.io/crates/skill-router`, etc.) do not exist until publication is executed.
- ONNX neural retrieval requires `--features onnx`, `ORT_DYLIB_PATH`, and explicitly staged local `all-MiniLM-L6-v2` artifacts; default build uses bundled SQLite FTS5 + BM25.

## 8. Exact Commands for Maintainer crates.io Publication
Authenticate locally with `cargo login` (or trigger `.github/workflows/publish-crates.yml` in GitHub Actions with `CARGO_REGISTRY_TOKEN` secret), then run:
```bash
node scripts/publish-crates.mjs --publish
```
After publication propagates, verify from a clean directory outside the repo:
```bash
cargo install skill-router --version 1.0.0-rc.1
skill-router --version
skill-router --help
cargo new skill-router-consumer && cd skill-router-consumer
cargo add skill-router@1.0.0-rc.1
cargo check
```
