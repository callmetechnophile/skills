# Skill Router V0.4 — Architecture & Dependency Decisions

## ADR-001: Preserve 13-Crate Workspace & Extend Existing Crates
- **Decision:** Keep the existing 13-crate Cargo workspace structure (`router-core`, `task-intelligence`, `issue-analyzer`, `skill-registry`, `skill-discovery`, `skill-ranking`, `skill-security`, `skill-activation`, `agent-orchestrator`, `runtime-adapters`, `skill-lifecycle`, `execution-engine`, `router-cli`) rather than fragmenting into new micro-crates, placing `CatalogueStore`/`SqliteCatalogueStore` & `IndexBuilder` in `skill-discovery` (or `skill-registry` traits + `skill-discovery` impl), `RetrievalBackend` & `EmbeddingProvider` in `skill-ranking`, and wiring them through `router-core` and `router-cli`.
- **Rationale:** Preserves V0.3 crate boundaries, minimizes build/CI overhead, and keeps V0.3 CLI/JSON contracts intact.

## ADR-002: SQLite Integration Choice (`rusqlite` with `bundled` vs `sqlx`)
- **Decision:** Selected **`rusqlite` (`0.32`, `features = ["bundled"]`)**. Do not add `sqlx`.
- **Rationale:**
  - **Binary size & compile speed:** Minimal dependency tree with no proc-macro compile-time DB requirement.
  - **Cross-platform:** `bundled` compiles `libsqlite3` statically with `SQLITE_ENABLE_FTS5` enabled on Linux, macOS, and Windows GNU/MSVC.
  - **Transactions & Concurrency:** Explicit `BEGIN IMMEDIATE` / `Transaction` support, `PRAGMA journal_mode = WAL`, `PRAGMA busy_timeout = 5000`, `PRAGMA foreign_keys = ON`.

## ADR-003: ONNX Runtime Integration & Model Selection
- **Decision:** Pending M2 evaluation (will compare candidate embedding models and `ort` feature-gated CPU inference).
