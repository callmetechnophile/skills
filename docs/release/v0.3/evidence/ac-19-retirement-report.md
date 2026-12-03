# RUST-AC-19 — Node.js V0.2 Runtime Retirement & Archive Report

- **Criterion:** `RUST-AC-19`
- **Status:** `PASS` (Executed after `RUST-AC-16` 7/7 parity and `RUST-AC-17` benchmark thresholds passed)
- **Active Production Engine:** Rust V0.3 (`skill-router`, 13-crate Cargo workspace)
- **Archived Reference Location:** `tests/legacy-v0.2-reference/`

## 1. Preconditions Verified Before Retirement
1. `RUST-AC-16`: `node scripts/parity-harness.mjs --rust-bin target/debug/skill-router.exe` passed **7/7** canonical E2E scenarios (`docs/release/v0.3/evidence/ac-16-parity-report.json`).
2. `RUST-AC-17`: `cargo bench -p router-core --bench router_benchmarks -- --enforce-thresholds` passed both thresholds (`Cold-start P95 = 3.189 ms < 20.0 ms`, `BM25 10k P95 = 8.175 ms < 50.0 ms`; `docs/release/v0.3/evidence/ac-17-benchmark-report.json`).

## 2. Retired & Archived Assets
Moved from active production paths to `tests/legacy-v0.2-reference/` via `git mv`:
- `src/` -> `tests/legacy-v0.2-reference/src/`
- `scripts/find-skill.mjs`, `install-skill.mjs`, `list-skills.mjs`, `sync-skillsdirectory.mjs`, `update-skills.mjs`, `verify-skills.mjs` -> `tests/legacy-v0.2-reference/scripts/`
- `tests/e2e/`, `tests/integration/`, `tests/unit/`, `tests/registry.test.mjs`, `tests/router.test.mjs` -> `tests/legacy-v0.2-reference/tests/`

Retained in active workspace:
- `scripts/parity-harness.mjs` (cross-engine differential parity test harness; auto-resolves archived Node.js V0.2 oracle in `tests/legacy-v0.2-reference/src/`)
- `docs/release/v0.3/evidence/` (historical parity, benchmark, and retirement evidence)

## 3. Production Entrypoint & CI Updates
- `package.json`: Bumped version to `0.3.0`; removed `sort`, `route`, `find`, `sync:catalog`, `install:skill`, `list:skills`, `verify:skills`, and `update:skills` Node.js production scripts; set `"test": "node scripts/parity-harness.mjs"` and `"test:legacy-archive": "node --test tests/legacy-v0.2-reference/tests/**/*.test.mjs"`.
- `.github/workflows/test.yml`: Replaced active `src/` Node.js syntax checks with `rust-ci` (building `router-cli` and running `RUST-AC-16` parity harness across Ubuntu, macOS, Windows), `rust-bench` (running `RUST-AC-17` enforced benchmarks on `ubuntu-latest`), and `legacy-archive-check` (running `npm run test:legacy-archive` and `catalog/manifest.json` integrity check on Node 20/22).
- `README.md`: Updated to document `skill-router` (Rust V0.3) as the sole production CLI and runtime.

## 4. Verification of Archived Reference Suite
- `npm run test:legacy-archive`: **33/33 passed, 0 failed** (`tests/legacy-v0.2-reference/tests/**/*.test.mjs`).
