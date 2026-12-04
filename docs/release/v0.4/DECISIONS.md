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
- **Acquisition & Security Policy:** No implicit network downloads. Models are installed explicitly via `model-install` (copying/verifying local artifacts or explicit URL with mandatory SHA-256 checksum verification against `model-manifest.json`, rejecting unpinned `"local"`/`"unknown"` revisions). When `onnxruntime` is not on the system library path, set `ORT_DYLIB_PATH` to the `onnxruntime` shared library (`ort` `load-dynamic`); missing/invalid `ORT_DYLIB_PATH` returns `EmbeddingError::InferenceFailed` without panicking. Live CPU inference is verified against `sentence-transformers/all-MiniLM-L6-v2` revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41` in `docs/release/v0.4/evidence/onnx-live-verification.md`.

## ADR-004: Defer Optional TUI (`ratatui`, Milestone 6)
- **Decision:** Defer the optional `ratatui` TUI (`V0.4-AC-07` / `OPT-03`) to post-V0.4.
- **Rationale:** Core V0.4 storage (`SqliteCatalogueStore`), optional ONNX inference (`OnnxEmbeddingProvider`), bounded 100k hybrid search, and CLI integration (`index`, `search`, `catalog-stats`, `model-*`) are complete and verified. Deferring the TUI avoids adding `ratatui`/`crossterm` terminal-raw-mode dependencies and cross-platform PTY test overhead without compromising core V0.4 reliability.

## ADR-005: Retrieval Strategy (`neural-only` When Neural Search Is Enabled) & Selectable Alternatives
- **Decision:** Keep `use_neural: false` and set `neural_weight: 1.0` in `EnterpriseSearchOptions::default()`, making **neural-only** (`RetrievalMode::HybridLexicalAndNeural { neural_weight: 1.0 }`) the selected ranking strategy when neural search (`--neural`) is enabled and the ONNX model loads successfully. Preserve deterministic BM25 fallback (`LexicalOnly`) whenever neural inference is unavailable, and keep `HybridCalibrated` and `HybridRrf` available only as selectable alternatives (not the default).
- **Rationale:** Controlled experiments on the 64-query provisional dataset (`42` tune / `22` held-out eval) showed uncalibrated BM25 (`norm_bm25` up to `1.0`) dominated cosine similarity (`[0.2, 0.7]`). `calibrated_w065` improved `eval` `MRR@10` from `0.410` to `0.607` and `Recall@10` from `0.600` to `0.758`, but `neural_only` (`all-MiniLM-L6-v2`) achieved the highest overall `eval` metrics (`MRR@10 = 0.735`, `Recall@10 = 0.817`, `nDCG@10 = 0.710`).
