# Automatic Agent Skill Router V0.3 (Rust Core)

A high-performance, 13-crate Rust skill discovery, multi-factor ranking, trust verification, activation planning, and workflow orchestration engine for AI agent runtimes (`antigravity`, `claude-code`, `codex`, `cursor`, `gemini-cli`, `copilot`).

---

## 1. Architecture Overview

The Rust V0.3 workspace (`skill-router`) executes the end-to-end routing and lifecycle pipeline as a self-contained native binary:

```text
USER TASK
    │
    ▼
Task Normalization & Domain Detection (`task-intelligence`)
    │
    ▼
Sort-the-Issue Triage & Complexity Analysis (`LOW` / `MEDIUM` / `HIGH`)
    │
    ▼
Component-Bounded Work Package Decomposition & Dependency DAG (`agent-orchestrator`)
    │
    ▼
Multi-Registry Discovery (Local, Installed, SkillsDirectory) (`skill-discovery`)
    │
    ▼
Hybrid Ranking (BM25 + Semantic Cosine + 5-Factor Weighted Reranking) (`skill-ranking`)
    │
    ▼
Static Security & Trust Scanner (Exfiltration, Overrides, Destructive Commands) (`skill-security`)
    │
    ▼
Exact Upstream Directory Resolution (GitHub Tree Inspection) (`skill-discovery`)
    │
    ▼
Workflow Mode Selection (Mode A Single, Mode B Multi, Mode C Sequential Fallback)
    │
    ▼
Skill Activation Planning & SHA-256 Directory Integrity Verification (`skill-activation`, `skill-lifecycle`)
```

---

## 2. Installation & Prerequisites

- **Rust Toolchain:** `stable` (with `cargo`, `clippy`, `rustfmt`)
- **Node.js (Test/Parity Harness Only):** `>= 20.0.0` (used only for the `RUST-AC-16` cross-engine differential parity harness and `tests/legacy-v0.2-reference/` archive)

```bash
git clone https://github.com/callmetechnophile/skills.git
cd skills
cargo build --release -p router-cli
cargo test --workspace
```

---

## 3. CLI Commands & Usage (`skill-router`)

Run via `cargo run -p router-cli -- ...` or the compiled `skill-router` binary:

### 3.1 Task Triage (`sort`)
Decomposes an engineering prompt into testable requirements, risks, unknowns, and component work packages:
```bash
# Human-readable output
skill-router sort "Fix authentication failures in Postgres"

# Machine-readable JSON output
skill-router sort "Build an application with frontend, backend, database, and auth" --json
```

### 3.2 End-to-End Task Routing (`route`)
Triages the task, discovers candidate skills, assesses trust, plans activation, and creates execution schedule:
```bash
skill-router route "Build a full-stack platform with frontend and database" --agent antigravity

# Machine-readable JSON execution plan (offline mode)
skill-router route "Optimize SQL queries" --json --no-network
```

### 3.3 Skill Discovery (`find`)
Searches across local repository skills, installed workspace skills, and the remote catalogue using hybrid ranking:
```bash
skill-router find "React performance optimization"
skill-router find "database migration" --json --limit 5
```

### 3.4 Catalogue Synchronization (`sync-catalog`)
Synchronizes public skill metadata from SkillsDirectory with pagination and interrupted-session resumption:
```bash
skill-router sync-catalog
skill-router sync-catalog --limit 50
skill-router sync-catalog --reset
```

### 3.5 Exact Skill Installation (`install-skill`)
Resolves the exact upstream skill directory from the repository tree before verifying and installing the skill directory at a pinned commit SHA. **Dry-run by default.**
```bash
# Plan installation (dry-run):
skill-router install-skill --repo owner/repo --skill exact-skill-folder --dry-run

# Execute installation after reviewing license and source:
skill-router install-skill --repo owner/repo --skill exact-skill-folder --execute
```

### 3.6 Installed Skill Lifecycle (`list-skills`, `verify-skills`, `check-updates`)
Persistently tracks installed skills in `.installed-skills.json` and guards against silent modification:
```bash
# List all recorded skills:
skill-router list-skills

# Verify cryptographic directory hashes and scan for modifications:
skill-router verify-skills

# Check for upstream updates (read-only):
skill-router check-updates
```

### 3.7 Enterprise SQLite Catalogue & Local ONNX Models (V0.4)
Index skills into SQLite (`catalog/skills.db`, WAL + FTS5) for bounded 100k+ search and optionally configure local CPU ONNX embeddings (`--features onnx`):
```bash
# Build/update SQLite FTS5 catalogue from local skills and JSON index
skill-router index --rebuild

# View SQLite catalogue and index statistics
skill-router catalog-stats --json

# Search SQLite FTS5 catalogue with bounded hybrid reranking (falls back to BM25 if ONNX is unavailable)
skill-router search "postgres query optimization" --ngram --json
skill-router search "postgres query optimization" --neural --no-network --json

# Explicit local ONNX model management (never auto-downloads)
# Note: `ort` uses `load-dynamic`; set ORT_DYLIB_PATH if onnxruntime is not in system PATH
# Pinned default model: sentence-transformers/all-MiniLM-L6-v2
#   revision: 1110a243fdf4706b3f48f1d95db1a4f5529b4d41 (Apache-2.0)
#   model.onnx sha256: 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452
skill-router model-info
skill-router model-install --model-file ./model.onnx --vocab-file ./vocab.txt --sha256 <64-hex-sha256>
skill-router model-verify

# Optional live-model retrieval quality & latency evaluation (requires ORT_DYLIB_PATH & installed model)
cargo bench -p router-core --features onnx --bench v04_onnx_live_eval -- --enforce-live
```

---

## 4. Key Subsystems

### 4.1 Hybrid Ranking Engine
Rank candidates using a 5-factor normalized score breakdown:
1. **Task Relevance (40%):** BM25 lexical token overlap + semantic vector similarity.
2. **Capability Completeness (20%):** Presence of descriptions, metadata, tags, and instructions.
3. **Provenance & Maintenance (15%):** Author reputation, verified flags, logarithmic star bonus.
4. **Security & Trust (15%):** Static scan trust status.
5. **Runtime Compatibility (10%):** Target agent runtime support.

### 4.2 Security & Trust Model
Treats all third-party skills as untrusted input.
- **Trust States:** `UNSCANNED`, `SCANNING`, `APPROVED`, `RESTRICTED`, `REJECTED`, `QUARANTINED`.
- **Static Rules:** Blocks prompt injection / developer instruction overrides, credential exfiltration, destructive shell operations (`rm -rf /`), base64 obfuscation, and unvetted downloads piped to shells.
- **Cryptographic Hashes:** Calculates canonical length-prefixed SHA-256 digests for all installed skill directories and loaded instructions.

### 4.3 Orchestration & Workflow Modes
- **Mode A (Single-agent):** For isolated, low-complexity tasks (`total_score <= 3`).
- **Mode B (Multi-agent):** For complex tasks with independent work packages when host subagent spawning is active.
- **Mode C (Sequential Fallback):** When multi-agent workflow is requested or needed, but the current runtime environment is single-session, the router schedules work packages sequentially in topological dependency order without falsely claiming parallel execution.

---

## 5. Testing, Parity & Benchmarks

Run the Rust workspace test suite, differential parity harness, and performance benchmarks:
```bash
# Rust unit and integration tests across all 13 crates
cargo test --workspace

# Cross-engine differential JSON-schema parity harness (RUST-AC-16)
node scripts/parity-harness.mjs --rust-bin target/debug/skill-router

# Enforced performance benchmarks (RUST-AC-17: Cold start P95 < 20ms, BM25 10k P95 < 50ms)
cargo bench -p router-core --bench router_benchmarks -- --enforce-thresholds
```

### Legacy V0.2 Reference Archive (`tests/legacy-v0.2-reference/`)
The obsolete Node.js V0.2 runtime (`src/` and legacy `scripts/*.mjs`) has been retired from production and archived under `tests/legacy-v0.2-reference/` exclusively as a historical parity oracle for `RUST-AC-16`. You can still run the archived V0.2 reference test suite via:
```bash
npm run test:legacy-archive
```

---

## 6. Release Roadmap

- **V0.1 (Legacy Prototype):** Initial proof-of-concept exploring keyword discovery and basic routing.
- **V0.2 (Node.js Baseline — Retired/Archived):** Historical baseline archived under `tests/legacy-v0.2-reference/` for parity verification (`RUST-AC-19`). Tag: `v0.2.0`.
- **V0.3 (Rust Core Engine):** Production 13-crate Cargo workspace (`router-core`, `task-intelligence`, `issue-analyzer`, `skill-registry`, `skill-discovery`, `skill-ranking`, `skill-security`, `skill-activation`, `agent-orchestrator`, `runtime-adapters`, `skill-lifecycle`, `execution-engine`, `router-cli`) providing native CLI distribution (`0.3.0` workspace/CLI package line; `0.3.3` release patch), sub-1ms cold start, and sub-50ms 10k-skill BM25 search.
- **V0.4 (Enterprise & Local Neural Models — Merged):** Adds `CatalogueStore` / `SqliteCatalogueStore` (`rusqlite` `bundled`, WAL, FTS5, 100k+ scale), `IndexBuilder`, `RetrievalBackend`, `EmbeddingProvider` + optional `--features onnx` (`ort` `load-dynamic` CPU inference for `all-MiniLM-L6-v2` with explicit SHA-256 verification and deterministic BM25 fallback), and reproducible 1k/10k/100k benchmarks in `benchmarks/v0.4/`. Optional `ratatui` TUI (`OPT-03`) remains deferred. Merged to `main` as `c1ba5f828b4a83c36623d5bad91cce2a79b1998f`.
- **V0.5 (Reliability & Resource Efficiency — Implementation Complete; Release Review):** Cross-process lifecycle locking/recovery, bounded-memory ONNX indexing, expanded retrieval evaluation, and cross-platform CI are complete on `feat/v0.5-reliability-resource-efficiency`. External blinded human annotation remains unverified; current retrieval labels and metrics are provisional, not independently validated. See `docs/architecture/V0.5_ENGINEERING_PLAN.md` and `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`.
