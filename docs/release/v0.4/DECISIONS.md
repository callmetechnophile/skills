# Skill Router V0.4 — Architecture & Dependency Decisions

## ADR-001: Preserve 13-Crate Workspace & Extend Existing Crates
- **Decision:** Keep the existing 13-crate Cargo workspace structure (`router-core`, `task-intelligence`, `issue-analyzer`, `skill-registry`, `skill-discovery`, `skill-ranking`, `skill-security`, `skill-activation`, `agent-orchestrator`, `runtime-adapters`, `skill-lifecycle`, `execution-engine`, `router-cli`) rather than fragmenting into new micro-crates, placing `CatalogueStore`/`SqliteCatalogueStore` & `IndexBuilder` in `skill-discovery` (or `skill-registry` traits + `skill-discovery` impl), `RetrievalBackend` & `EmbeddingProvider` in `skill-ranking`, and wiring them through `router-core` and `router-cli`.
- **Rationale:** Preserves V0.3 crate boundaries, minimizes build/CI overhead, and keeps V0.3 CLI/JSON contracts intact.

## ADR-002: SQLite Integration Choice (`rusqlite` with `bundled` vs `sqlx`)
- **Decision:** Pending M1 evaluation (will compare `rusqlite` vs `sqlx` on binary size, build complexity, async compatibility, transactions, cross-platform Windows GNU/MSVC + macOS + Linux support, and FTS5 support).

## ADR-003: ONNX Runtime Integration & Model Selection
- **Decision:** Pending M2 evaluation (will compare candidate embedding models and `ort` feature-gated CPU inference).
