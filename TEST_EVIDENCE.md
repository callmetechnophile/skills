# Test & Verification Evidence (`task-7112`)

All checks below were executed on Windows (`+stable-x86_64-pc-windows-gnu`, `rustc 1.100.0`, `node v22.22.3`, `Python 3.13.9`) after the final code/doc edits, exiting with code `0`.

| Suite / Command | Result | Scope / Notes |
| :--- | :--- | :--- |
| `cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check` | **PASS** (exit `0`) | Full workspace formatting |
| `cargo +stable-x86_64-pc-windows-gnu check --workspace --all-targets --locked` | **PASS** (exit `0`) | All 13 crates + bins/tests/benches |
| `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets --all-features --locked -- -D warnings` | **PASS** (exit `0`) | Zero warnings with `--all-features` |
| `cargo +stable-x86_64-pc-windows-gnu doc --workspace --no-deps --locked` | **PASS** (exit `0`) | 13 crates documented cleanly |
| `cargo +stable-x86_64-pc-windows-gnu build --release -p router-cli --locked` | **PASS** (exit `0`) | Produces `skill-router 1.0.0-rc.1` |
| `cargo +stable-x86_64-pc-windows-gnu test --workspace --locked` | **136 passed, 0 failed, 1 ignored** | `agent-orchestrator` (2), `execution-engine` (2), `issue-analyzer` (2), `router-cli` unit (3) + `cli_integration` (12) + `offline_onnx_integration` (1 passed, 1 ignored requiring local model + `ORT_DYLIB_PATH`), `router-core` (9), `runtime-adapters` (1), `skill-activation` (6), `skill-discovery` (8), `skill-lifecycle` unit (44) + `m0` (1) + `m1` (5), `skill-ranking` (29), `skill-registry` (3), `skill-security` (5), `task-intelligence` (3) |
| `node scripts/parity-harness.mjs --rust-bin target/release/skill-router.exe` | **7/7 PASSED** | Scenarios 1–7 (`RUST-AC-16`) |
| `npm run verify:router` | **PASS** | `3241` skills (`3239` community, `2` core) |
| `npm run test:router` | **7/7 PASSED** | Index validation unit suite |
| `npm run test:legacy-archive` | **33/33 PASSED** | Legacy V0.2 reference parity |
| `cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench router_benchmarks -- --enforce-thresholds` | **PASS** | Cold-start P95 `0.131ms` (<20ms), BM25 10k P95 `10.728ms` (<50ms) |
| `python benchmarks/v0.5/annotation_package/validate_package.py` | **PASS** | `v1.3.0`, 96 queries, 532 pairs, 0 leaks, SHA-256 verified |
| `python benchmarks/v0.5/annotation_package/test_annotation_pipeline.py -v` | **17/17 OK** | Annotation pipeline unit suite |
