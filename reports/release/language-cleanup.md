# Language & Dead-Code Cleanup Audit (Agent C)

- **Objective:** Eliminate the redundant Node.js/TypeScript Skill Router product runtime while preserving Rust as the single authoritative engine and keeping all required JS/Python automation and community skills intact.
- **Commit:** `2f783aeb` (`25 files changed, 1 insertion, 2447 deletions`).

## Removed (Redundant Node.js Runtime)
| Path | Language | Reason for Removal |
| :--- | :--- | :--- |
| `node/**` (21 files) | TypeScript / JS / JSON | Duplicate Skill Router CLI & runtime implementation competing with Rust `skill-router` |
| `scripts/conformance.mjs` | JavaScript | Dual-runtime conformance script comparing removed `node/dist/cli/index.js` against Rust |
| `.github/workflows/test.yml` (`node-dual-native` job) | YAML | CI job testing removed `node/` package |
| `.gitignore` (`node/*`, `*.tgz`) | Config | Ignore rules for removed `node/` build artifacts |

## Preserved (Operational Automation, Parity & Community Assets)
| Path | Language | Purpose |
| :--- | :--- | :--- |
| `crates/**` | Rust | Authoritative Skill Router workspace (`skill-router` + 12 `skill-router-*` crates) |
| `spec/**` | JSON / Schema | Shared schemas, CLI contract, security rules, and config schema |
| `scripts/router-index.mjs`, `scripts/router-index.test.mjs` | JavaScript | `router.md` index generator and validator (`verify:router`, `test:router`) |
| `scripts/parity-harness.mjs` | JavaScript | Rust-vs-V0.2 differential parity harness (`RUST-AC-16`) |
| `scripts/publish-crates.mjs` | JavaScript | Topological crates.io packaging & publication script |
| `tests/legacy-v0.2-reference/**` | JavaScript | Legacy V0.2 reference test suite (`test:legacy-archive`) |
| `benchmarks/v0.5/annotation_package/*.py` | Python | AC-08 annotation & scoring tooling |
| `skills/**` | Markdown / JS / TS / HTML / CSS | Community & core skills (including Dependabot-updated `design-how-make-motion`) |
