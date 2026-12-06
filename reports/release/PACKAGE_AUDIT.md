# Cargo Package Audit (Agent B)

- **Workspace Version:** `1.0.0-rc.1` (`edition = "2021"`, `rust-version = "1.89"`, `license = "Apache-2.0"`)
- **Public Package Identity:**
  - Package: `skill-router` (`crates/router-cli/Cargo.toml`)
  - Library: `skill_router` (`crates/router-cli/src/lib.rs`)
  - Binary: `skill-router` (`crates/router-cli/src/main.rs`)
- **All 13 Crates Verified (`publish = false` removed, metadata complete, `readme = "../../README.md"`):**
  1. `skill-router-task-intelligence`
  2. `skill-router-skill-registry`
  3. `skill-router-runtime-adapters`
  4. `skill-router-issue-analyzer`
  5. `skill-router-skill-discovery`
  6. `skill-router-skill-ranking` (optional `onnx` -> `ort = "2.0.0-rc.10"`)
  7. `skill-router-skill-security`
  8. `skill-router-skill-activation`
  9. `skill-router-agent-orchestrator`
  10. `skill-router-skill-lifecycle`
  11. `skill-router-execution-engine`
  12. `skill-router-core`
  13. `skill-router`
- **crates.io Availability Check:** All 13 names returned `UNPUBLISHED (404)`.
