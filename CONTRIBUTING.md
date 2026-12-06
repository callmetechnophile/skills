# Contributing to Skill Router

## Prerequisites
- **Rust:** `stable` (Edition `2021`, `rust-version = "1.88"`, with `clippy` and `rustfmt`). On Windows without MSVC `link.exe`, use `+stable-x86_64-pc-windows-gnu`.
- **Node.js `>= 20`:** Required for `router.md` index validation (`npm run verify:router`, `npm run test:router`), parity harness (`scripts/parity-harness.mjs`), and archived V0.2 reference tests (`npm run test:legacy-archive`).
- **Python `>= 3.10`:** Required for `benchmarks/v0.5/annotation_package/` validation.

## Development Workflow
1. Branch from `main` (never commit directly to `main`).
2. Keep changes focused, preserve existing comments/docstrings, and add regression tests for every bug fix.
3. Run all local quality gates before opening a PR:
   ```bash
   cargo fmt --all -- --check
   cargo check --workspace --all-targets --locked
   cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
   cargo doc --workspace --no-deps --locked
   cargo test --workspace --locked
   npm run verify:router
   npm run test:router
   npm run test:legacy-archive
   ```
4. Do not modify `benchmarks/v0.5/real_queries_v3.json` or tune retrieval parameters against the held-out `eval` split.
5. Never commit secrets, credentials, `.env`, or downloaded ONNX model binaries.
