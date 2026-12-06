# Skill Router Architecture (`1.0.0-rc.1`)

Skill Router is a **CLI-only, 13-crate Rust workspace** (`skill-router` binary) for deterministic task triage, multi-source skill discovery, hybrid lexical/neural retrieval with out-of-domain abstention, static trust scanning, and crash-recoverable skill lifecycle management.

## Workspace Crates (13 Members)

1. `task-intelligence` — Deterministic task normalization and complexity scoring (`LOW` / `MEDIUM` / `HIGH`).
2. `issue-analyzer` — Component-bounded issue decomposition (`sort-the-issue`).
3. `skill-registry` — `SKILL.md` frontmatter parsing, canonical length-prefixed directory SHA-256, and `CatalogueStore` traits.
4. `skill-discovery` — `LocalRegistry`, `InstalledRegistry`, `SkillsDirectoryRegistry`, `DirectoryResolver`, and `SqliteCatalogueStore` (`rusqlite 0.32` `bundled`, WAL mode, `busy_timeout = 5000 ms`, FTS5 `porter unicode61`).
5. `skill-ranking` — `LexicalMatcher` (BM25 + IDF coverage), `EmbeddingMatcher` (3-gram), `HybridRanker`, `HybridRetrievalBackend` (`ConfidenceBand`, rank-1 abstention gate), `OnnxEmbeddingProvider` (`--features onnx`, `ort 2.0.0-rc.10` `load-dynamic`), and `ModelManager`.
6. `skill-security` — Static `TrustScanner` (`Approved` / `Restricted` / `Quarantined` / `Rejected` / `Unscanned` / `Scanning`), `TrustScanner::scan_with_commit`, and `TrustPolicy`.
7. `skill-activation` — `ActivationEngine` enforcing `TrustPolicy` and SHA-256 content-hash verification.
8. `skill-lifecycle` — `InstalledTracker` with `fd-lock` advisory locking (`<ledger>.lock`, `10 s` timeout), `.skill-router-tx.json` crash recovery, `plan_uninstall()`, same-parent backup staging, and symlink/ancestor containment checks.
9. `agent-orchestrator` — Dependency DAG topological scheduling and Mode A/B/C selection.
10. `runtime-adapters` — Target runtime adapters (`antigravity`, `claude-code`, `codex`, `cursor`, `gemini-cli`, `copilot`).
11. `execution-engine` — Multi-wave execution plan formatting and handoff.
12. `skill-router-core` (`router_core`) — `SkillRouter` orchestration facade (`sort`, `route`, `find`, `search_catalogue`).
13. `skill-router` (`skill_router`) — `skill-router` Clap CLI binary (20 subcommands, `--json`, `NO_COLOR` / `IsTerminal`) and public Rust library facade.

## Retrieval & Confidence Architecture
- **Catalogue Search (`search_catalogue`):** Bounded FTS5 candidate generation (`<= 500`) followed by `HybridRetrievalBackend` reranking. Uses `model_id@model_revision` + `content_sha256` cache keys in `skill_embeddings`.
- **Absolute Confidence Calibration:** `abs_lex` (`0.60 * idf_coverage + 0.40 * bm25_sat`) + raw cosine `abs_sem` without per-query min-max stretching or provenance inflation. Abstains deterministically when `top_confidence < 0.42` (`ranked[0]` rank-1 gate).
- **Automatic Fallback:** If ONNX is not compiled, `ORT_DYLIB_PATH` is unset, or model verification fails, `HybridRetrievalBackend` falls back deterministically to BM25 (`LexicalOnly`, `fallback_used = true`). Opt-in 3-gram (`--ngram`) is never an automatic fallback.

## Lifecycle & Security Boundaries
- `SkillRouter::route` scans `SKILL.md` and supporting files (`<= 512 KB`) for local skills and monotonically escalates ledger `security_status` for installed skills.
- Arbitrary third-party script execution is intentionally disabled.
- `sync_parent_dir` durability calls run on Unix (`#[cfg(unix)]`) and are no-ops on Windows.
