# Crates.io Packaging & Distribution Architecture (`skill-router`)

**Status:** Approved & Verified (Dry-Run)  
**Target Public Crate:** `skill-router` (`[[bin]] skill-router`, `[lib] skill_router`)  
**Target Version:** `1.0.0-rc.1` (pre-release; crates.io publication requires explicit maintainer approval)  
**MSRV:** Rust `1.89`  
**License:** `Apache-2.0`

---

## 1. Architecture Evaluation: A vs. B

| Criterion | Architecture A (Single Consolidated Crate) | Architecture B (`skill-router` + 12 `skill-router-*` Crates) |
| :--- | :--- | :--- |
| **Number of published packages** | 1 | 13 (`skill-router` + 12 `skill-router-*`) |
| **Dependency complexity** | Low at publish time; high internal refactoring | Explicit topological DAG; zero internal refactoring |
| **Public API stability** | Single facade (`skill_router`) | Single public facade (`skill_router`) + preserved internal `[lib] name` aliases |
| **Maintenance & migration risk** | High: requires moving 13 crates, rewriting all `use` paths, and re-homing crate-level integration tests and benchmarks (`v06_confidence_eval`, `m0_concurrency_repro`, `m1_durability_tests`) | Low: preserves all existing crate boundaries, unit/integration tests, and benchmarks intact |
| **Consumer installation** | `cargo install skill-router` / `skill-router = "..."` | Identical: `cargo install skill-router` / `skill-router = "..."` |
| **Versioning overhead** | Single version | Lockstep workspace version (`1.0.0-rc.1`) managed via `[workspace.package]` |

### Decision: **Architecture B** (`skill-router` + 12 `skill-router-*` internal crates)

Architecture B is selected because:
1. It delivers the exact user and consumer experience (`cargo install skill-router`, `skill-router` CLI, `use skill_router::SkillRouter;`).
2. It preserves all existing 13-crate tests, benches, and `#[cfg(test)]` boundaries without destabilizing the V0.6/V1.0-rc.1 codebase.
3. All 13 crate names were verified available (`HTTP 404`) on crates.io (`https://crates.io/api/v1/crates/<name>`).
4. `[lib] name = "..."` and Cargo dependency aliases (`package = "skill-router-*"`) preserve internal Rust import paths without source-wide churn.

---

## 2. Topological Publication Order

Internal crates must be published in strict topological order (leaves first, `skill-router` last):

1. **Level 0 (Leaves):**
   - `skill-router-task-intelligence` (`crates/task-intelligence`)
   - `skill-router-skill-registry` (`crates/skill-registry`)
   - `skill-router-runtime-adapters` (`crates/runtime-adapters`)
2. **Level 1:**
   - `skill-router-issue-analyzer` (`crates/issue-analyzer`)
   - `skill-router-skill-discovery` (`crates/skill-discovery`)
   - `skill-router-skill-ranking` (`crates/skill-ranking`)
   - `skill-router-skill-security` (`crates/skill-security`)
3. **Level 2:**
   - `skill-router-skill-activation` (`crates/skill-activation`)
   - `skill-router-agent-orchestrator` (`crates/agent-orchestrator`)
   - `skill-router-skill-lifecycle` (`crates/skill-lifecycle`)
4. **Level 3:**
   - `skill-router-execution-engine` (`crates/execution-engine`)
5. **Level 4 (Core Orchestration):**
   - `skill-router-core` (`crates/router-core`)
6. **Level 5 (Public CLI & Library Facade):**
   - `skill-router` (`crates/router-cli`)

---

## 3. Dependency & Feature Policy

- **Default features (`default = []`):** Pure Rust + bundled SQLite FTS5 (`rusqlite = { version = "0.41", features = ["bundled"] }`), zero ONNX/Node.js runtime requirements.
- **Optional ONNX (`onnx`):** `ort = { version = "2.0.0-rc.10", default-features = false, features = ["std", "load-dynamic"], optional = true }`. Remains optional so default `cargo install skill-router` requires no native ONNX Runtime shared library (`libonnxruntime.so` / `onnxruntime.dll`) or model weights.
- **Version & Pre-Release Policy:** `1.0.0-rc.1` is retained until crates.io publication and external `V0.5-AC-08` review/maintainer sign-off promote it to `1.0.0`. Never auto-publish on branch pushes.
