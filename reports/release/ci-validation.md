# CI and Test Validation (Agent D)

Executed on Windows (`stable-x86_64-pc-windows-gnu`, Rust `1.89+`, Node `v22.22.3`):

- `cargo fmt --all -- --check`: **PASS**
- `cargo check --workspace --all-targets --locked`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: **PASS**
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`: **PASS**
- `cargo test --workspace --locked` (including `3` `skill_router` doctests): **PASS** (`test_live_offline_onnx_inference_and_determinism` ignored without local ONNX model/`ORT_DYLIB_PATH`)
- `npm run verify:router`: **PASS** (`3241` skills verified against `router.md`)
- `npm run test:router`: **PASS** (`7/7`)
- `npm run test:legacy-archive`: **PASS** (`33/33`)
- `cargo package --workspace --locked`: **PASS** (13 `.crate` archives verified via `tmp-registry`)
- Linux/macOS CI runners & `cargo-audit` / `cargo-deny`: configured in `.github/workflows/test.yml` (remote execution **NOT VERIFIED** locally).
