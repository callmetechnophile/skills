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
- **ONNX Crate:** `ort = { version = "2.0.0-rc.10", default-features = false, features = ["std", "ndarray", "load-dynamic"] }` behind optional Cargo feature `onnx` in `skill-ranking`, `router-core`, and `router-cli`.
  - Using `load-dynamic` avoids build-time native binary downloads, respects offline environments, and works across Linux/macOS/Windows without MSVC-only static linking requirements.
- **Candidate Model Comparison:**
  1. `sentence-transformers/all-MiniLM-L6-v2` (384 dims, Apache-2.0, ~23 MB INT8 / ~90 MB FP32, WordPiece 256 max tokens, low CPU latency & RAM) — **Selected Default**.
  2. `BAAI/bge-small-en-v1.5` (384 dims, MIT, ~34 MB INT8 / ~133 MB FP32, slightly higher latency).
  3. `intfloat/e5-small-v2` (384 dims, MIT, requires asymmetric `"query: "` / `"passage: "` prefixing).
  4. `nomic-ai/nomic-embed-text-v1.5` (768 dims, Apache-2.0, ~547 MB, too heavy for <20ms/50ms local CLI budgets).
- **Acquisition & Security Policy:** No implicit network downloads. Models are installed explicitly via `model-install` (copying/verifying local artifacts or explicit URL with mandatory SHA-256 checksum verification against `model-manifest.json`).
