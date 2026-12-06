# Rust Architecture & Manifest Audit (Agent B)

- **Authoritative Runtime:** Rust (`13`-crate workspace, MSRV `1.89`, `edition = "2021"`, `Apache-2.0`).
- **Public Package Identity:**
  - Package: `skill-router` (`crates/router-cli/Cargo.toml`, `version = "1.0.0-rc.1"`)
  - Library: `skill_router` (`crates/router-cli/src/lib.rs`)
  - Binary: `skill-router` (`crates/router-cli/src/main.rs`)
- **Features:**
  - `default = []` (bundled SQLite FTS5 via `rusqlite 0.41`, zero ONNX/Node.js runtime dependency).
  - `onnx = ["router-core/onnx", "skill-ranking/onnx"]` -> `ort = { version = "2.0.0-rc.10", default-features = false, features = ["std", "load-dynamic"], optional = true }`.
- **Internal Namespace (`skill-router-*`):**
  - All 12 internal crates use `skill-router-*` package names with preserved `[lib] name = "..."` aliases (`task_intelligence`, `skill_registry`, `runtime_adapters`, `issue_analyzer`, `skill_discovery`, `skill_ranking`, `skill_security`, `skill_activation`, `agent_orchestrator`, `skill_lifecycle`, `execution_engine`, `router_core`).
  - Zero `publish = false` blockers remain; all internal dependencies specify `version = "1.0.0-rc.1"` + workspace `path`.
