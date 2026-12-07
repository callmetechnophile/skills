# Skill Router

**A 13-crate Rust CLI and library workspace for deterministic task triage, skill catalogue indexing, hybrid lexical/neural retrieval, static trust scanning, and crash-recoverable skill lifecycle management.**

---

## 1. Project Identity

- **Project Name:** Skill Router (`skill-router` CLI & `skill_router` Rust library / `skill-router-core` workspace)
- **Technical Description:** Native Rust workspace for decomposing developer tasks, indexing and searching large skill catalogues (`3,241+` skills), scanning third-party skill instructions for security risks, and managing cross-process-safe local skill installations.
- **Problem Statement:** AI coding agents need reliable, low-latency, offline-capable discovery and safe installation of domain-specific skills without silent ledger corruption, unbounded embedding memory spikes, or unvetted remote code execution.
- **Intended Users:** AI agent runtime integrators (`antigravity`, `claude-code`, `codex`, `cursor`, `gemini-cli`, `copilot`), CLI developers, and retrieval/reliability researchers.
- **Current Release Status:** `1.0.0-rc.1` published on [crates.io](https://crates.io/crates/skill-router/1.0.0-rc.1) and as a [GitHub Pre-release (`v1.0.0-rc.1`)](https://github.com/callmetechnophile/skills/releases/tag/v1.0.0-rc.1); `V0.5-AC-08` external human review remains **DEFERRED**.
- **Repository:** https://github.com/callmetechnophile/skills
- **crates.io Package:** https://crates.io/crates/skill-router
- **License:** `Apache-2.0` (verified in `Cargo.toml`)

---

## 2. Engineering Overview

Skill Router is a **strictly CLI-first product** (no GUI, Electron/Tauri shell, or web dashboard; `OPT-03` optional `ratatui` TUI remains deferred/unimplemented). It operates as a single compiled native binary (`skill-router`) backed by 13 modular Rust crates:

- **Implemented:**
  - Task normalization, complexity scoring, and component-bounded work-package decomposition (`sort`, `route`).
  - Multi-source skill discovery across local directories, `.installed-skills.json`, `catalog/skillsdirectory-index.json`, and SQLite FTS5 (`catalog/skills.db`).
  - Hybrid ranking with BM25 lexical scoring, character 3-gram similarity, optional local ONNX neural embeddings (`all-MiniLM-L6-v2`), RRF, and calibrated score fusion, with deterministic offline BM25 fallback.
  - Static trust scanning (`TrustScanner` / `TrustPolicy`) and canonical length-prefixed SHA-256 directory verification.
  - Cross-process `fd-lock` advisory locking, `.skill-router-tx.json` crash recovery, and dangling-symlink-safe rollback (`install-skill`, `verify-skills`, `list-skills`, `check-updates`).
- **Implemented (V0.6 on `main`):**
  - Absolute retrieval confidence calibration (`ConfidenceBand`, IDF-weighted lexical coverage + raw cosine similarity) and rank-1 out-of-domain abstention (provisional pending expanded independent negative-query evaluation).
- **Planned / Deferred:**
  - `V0.5-AC-08`: Independent blinded human relevance annotation (`NOT VERIFIED`; annotation package `v1.3.0` also provides single-reviewer provisional evaluation via `score_annotations.py --mode single` -> `single-reviewer-provisional`, which keeps `V0.5-AC-08: NOT VERIFIED` and hard-blocks `human-audited-v3` promotion).
  - `OPT-03`: Optional `ratatui` TUI (deferred).

---

## 3. Architecture

### Workspace Crates (13 Members — Published at `1.0.0-rc.1`)

End users only need to install **`skill-router`** (`cargo install skill-router --version 1.0.0-rc.1`); Cargo resolves the internal workspace crates automatically.

| Crate (crates.io) | Responsibility | Key Interfaces | Internal Dependencies | Pipeline Position |
|---|---|---|---|---|
| `skill-router-task-intelligence` | Task normalization & complexity scoring (`LOW`/`MEDIUM`/`HIGH`) | `TaskNormalizer`, `ComplexityAnalyzer` | None | Stage 1 (Triage) |
| `skill-router-issue-analyzer` | Component-bounded issue decomposition (`sort-the-issue`) | `IssueSorter` | `skill-router-task-intelligence` | Stage 2 (Decompose) |
| `skill-router-skill-registry` | `SKILL.md` frontmatter parsing, canonical directory SHA-256, store traits | `SkillMetadata`, `CatalogueStore`, `IndexBuilder`, `compute_directory_sha256` | None | Core Data / Traits |
| `skill-router-skill-discovery` | Local, installed, GitHub tree, and SQLite FTS5 catalogue search/sync | `LocalRegistry`, `SqliteCatalogueStore`, `DirectoryResolver` | `skill-router-skill-registry` | Stage 3 (Discover) |
| `skill-router-skill-ranking` | BM25, 3-gram, ONNX embedding provider, hybrid fusion backends | `LexicalMatcher`, `HybridRetrievalBackend`, `EmbeddingProvider`, `ModelManager` | `skill-router-skill-registry` | Stage 4 (Rank) |
| `skill-router-skill-security` | Static prompt-injection, exfiltration, and destructive-command scanner | `TrustScanner`, `TrustPolicy` | `skill-router-skill-registry` | Stage 5 (Trust Gate) |
| `skill-router-skill-activation` | Activation planning and directory hash verification | `ActivationPlanner` | `skill-router-skill-registry`, `skill-router-skill-security` | Stage 6 (Activate) |
| `skill-router-skill-lifecycle` | Cross-process `fd-lock`, transactional install/rollback, `recover()` | `InstalledTracker`, `InstallOptions` | `skill-router-skill-registry`, `skill-router-skill-discovery`, `skill-router-skill-security` | Lifecycle / Persistence |
| `skill-router-agent-orchestrator` | Dependency DAG topological scheduling & mode selection (A/B/C) | `DependencyGraph` | None | Stage 7 (Schedule) |
| `skill-router-runtime-adapters` | Target runtime configuration formatting (`antigravity`, `codex`, etc.) | `RuntimeAdapter` | None | Stage 8 (Adapt) |
| `skill-router-execution-engine` | Multi-wave execution plan formatting & handoff | `ExecutionEngine` | `skill-router-agent-orchestrator`, `skill-router-runtime-adapters` | Stage 9 (Execute Plan) |
| `skill-router-core` | End-to-end orchestration, `search_catalogue()`, bounded chunk indexing | `SkillRouter`, `RouteOptions`, `EnterpriseSearchResult` | All 11 domain crates above | Facade / Orchestrator |
| **`skill-router`** | **Primary CLI binary (`skill-router`) & public `skill_router` library** | `SkillRouter`, `Cli`, `Commands` | `skill-router-core` + domain crates | **Single Public Entrypoint** |

### Data Flow

```mermaid
flowchart LR
    Q["User Task / Query"] --> TI["task-intelligence + issue-analyzer"]
    TI --> SD["skill-discovery (Local / JSON / SQLite FTS5)"]
    SD --> SR["skill-ranking (BM25 / 3-gram / Optional ONNX)"]
    SR --> SS["skill-security (TrustScanner / TrustPolicy)"]
    SS --> SA["skill-activation + agent-orchestrator"]
    SA --> EE["execution-engine + runtime-adapters"]
    EE --> OUT["CLI / JSON Output"]
    SL["skill-lifecycle (fd-lock + .skill-router-tx.json)"] -.-> SD
```

---

## 4. Retrieval Architecture

- **SQLite FTS5 + BM25:** `SqliteCatalogueStore` (`rusqlite` with `bundled` SQLite, WAL mode, `5000 ms` busy timeout) indexes skill names, descriptions, and tags for fast lexical retrieval (`LexicalMatcher`).
- **Optional ONNX Runtime (`--features onnx`):** Uses `ort` (`2.0.0-rc.10`, `load-dynamic` CPU) with `WordPieceTokenizer` (`MAX_SEQ_LEN = 256`, `MAX_INPUT_BYTES = 16 KB`, `MAX_WORD_CHARS = 200`) and dynamic per-batch `seq_len` padding (`DEFAULT_INDEX_BATCH_SIZE = 16`).
- **Pinned Default Model:** `sentence-transformers/all-MiniLM-L6-v2` (revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, Apache-2.0, `model.onnx` SHA-256 `6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`). Models are **never auto-downloaded**; they must be explicitly installed and verified via `model-install` and `model-verify`.
- **Hybrid Modes & Fallback:** Supports `LexicalOnly`, `HybridLexicalAndNgram`, `HybridLexicalAndNeural`, `HybridRrf`, and `HybridCalibrated`. If ONNX is not compiled, `ORT_DYLIB_PATH` is missing, or the model fails SHA-256 verification, `HybridRetrievalBackend` falls back deterministically to BM25 and records `fallback_used = true` with `fallback_reason`.
- **Absolute Confidence Calibration & Abstention (V0.6):** `HybridRetrievalBackend` computes absolute lexical (`idf_coverage` + saturated BM25) and raw cosine semantic confidence (`ConfidenceBand`: `High`, `Medium`, `Low`, `Insufficient`) without min-max stretching or provenance inflation, and enforces a rank-1 abstention gate (`top_confidence < 0.42` -> `abstained: true`, `results: []`). See [V0.6_CONFIDENCE_CALIBRATION.md](docs/release/v0.6/V0.6_CONFIDENCE_CALIBRATION.md).

---

## 5. Installation and Prerequisites

Skill Router `1.0.0-rc.1` is published on [crates.io](https://crates.io/crates/skill-router/1.0.0-rc.1) (`cargo install skill-router --version 1.0.0-rc.1`) and can also be built from source.

### Supported Operating Systems (CI-Verified)
- **Linux** (`ubuntu-latest`)
- **macOS** (`macos-latest`)
- **Windows** (`windows-latest`)

### Prerequisites
- **Rust Toolchain:** `stable` (MSRV `1.89`, Edition `2021`, with `cargo`, `rustfmt`, `clippy`). On Windows, the default MSVC target requires Visual Studio C++ Build Tools (`link.exe`); alternatively install and invoke the GNU toolchain (`cargo +stable-x86_64-pc-windows-gnu ...`).
- **Git**
- **SQLite / FTS5:** Bundled via `rusqlite` (`features = ["bundled"]`); no system SQLite installation required.
- **Node.js `>= 20` (Optional, tests/parity only):** Required only for `npm run test:legacy-archive` and `scripts/parity-harness.mjs`.
- **Python `>= 3.10` (Optional, annotation pipeline only):** Required only for `benchmarks/v0.5/annotation_package/` scripts.
- **ONNX Runtime (Optional, `--features onnx` only):** Shared library (`libonnxruntime.so` / `libonnxruntime.dylib` / `onnxruntime.dll`) pointed to by `ORT_DYLIB_PATH`.

### Optional Offline ONNX Setup
```bash
# 1. Point ort (load-dynamic) to your ONNX Runtime shared library
export ORT_DYLIB_PATH=/path/to/libonnxruntime.so   # Windows PowerShell: $env:ORT_DYLIB_PATH="C:\path\to\onnxruntime.dll"

# 2. Build with ONNX support
cargo build --release -p skill-router --features onnx

# 3. Install & verify local model artifacts (never auto-downloaded)
./target/release/skill-router model-install \
  --model-file ./model.onnx \
  --vocab-file ./vocab.txt \
  --sha256 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452 \
  --revision 1110a243fdf4706b3f48f1d95db1a4f5529b4d41 \
  --license Apache-2.0
./target/release/skill-router model-verify
```

### Troubleshooting
- **ONNX runtime not found at runtime:** Ensure `ORT_DYLIB_PATH` points directly to the `onnxruntime` dynamic library file (`onnxruntime.dll`, `libonnxruntime.so`, or `libonnxruntime.dylib`).
- **Windows symbolic-link tests skipped:** Creating OS symlinks on Windows requires Developer Mode or `SeCreateSymbolicLinkPrivilege`; symlink tests skip gracefully when unprivileged.
- **Network-disabled runs:** Pass `--no-network` to `skill-router` CLI commands to disable all upstream HTTP calls.

---

## 6. Installation, Quick Start & Build from Source

### Quick Start (crates.io & Git Installation)
```bash
# Install from crates.io (single primary user-facing CLI entrypoint):
cargo install skill-router --version 1.0.0-rc.1

# Or install directly from source/Git on this branch:
cargo install --git https://github.com/callmetechnophile/skills.git --package skill-router
skill-router --version
skill-router --help
skill-router doctor --json
skill-router sort "Optimize Postgres query latency" --json
```
*(On Windows without Visual Studio C++ Build Tools `link.exe`, pass `+stable-x86_64-pc-windows-gnu` to `cargo`. Minimum Supported Rust Version: `1.89`. Published on [crates.io](https://crates.io/crates/skill-router); see [CRATES_IO_ARCHITECTURE.md](docs/release/CRATES_IO_ARCHITECTURE.md) and [INSTALLATION_AND_RELEASE_GUIDE.md](docs/release/v0.5/INSTALLATION_AND_RELEASE_GUIDE.md).)*

### Rust Library Usage (`skill_router`)
```toml
[dependencies]
skill-router = "1.0.0-rc.1"
```
```rust
use skill_router::SkillRouter;

let router = SkillRouter::new(".", true); // offline mode
```

### Upgrade & Uninstall
```bash
# Upgrade CLI binary
cargo install skill-router --force

# Uninstall CLI binary only (preserves .agents/skills/, .installed-skills.json, .skill-router/, and catalog/)
cargo uninstall skill-router
```

### Build from Source

```bash
git clone https://github.com/callmetechnophile/skills.git
cd skills
rustc --version
cargo --version

# Format, check, lint, test, and build
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo build --release -p skill-router

# Optional ONNX build & checks
cargo test -p skill-router-skill-ranking --features onnx
cargo check -p skill-router --features onnx
```

---

## 7. CLI Usage and Examples

For detailed installation, Windows toolchain, ONNX staging, upgrade/rollback, and crate publication instructions, see [CRATES_IO_ARCHITECTURE.md](docs/release/CRATES_IO_ARCHITECTURE.md) and [INSTALLATION_AND_RELEASE_GUIDE.md](docs/release/v0.5/INSTALLATION_AND_RELEASE_GUIDE.md).

Inspect all options via `cargo run -p skill-router -- --help` (or `skill-router --help`).

### Global Options & Terminal Output
- `--root <ROOT>`: Workspace root directory (default: `.`)
- `--config <CONFIG>`: Path to `skill-router.config.json`
- `--json`: Emit machine-readable JSON (disables ANSI colors)
- `--workflow <WORKFLOW>`: `auto`, `single`, or `multi` (default: `auto`)
- `--agent <AGENT>`: Target agent runtime (default: `antigravity`)
- `--no-network`: Disable remote network requests
- `-h, --help`, `-V, --version`
- **TTY & Color Behavior (`IsTerminal` + `NO_COLOR`):** Interactive terminals receive clean ANSI-colored headings/status labels; piped/redirected output, `--json`, and runs with `NO_COLOR` set emit plain uncolored text.

### Available Subcommands (20)
- `sort`: Execute mandatory sort-the-issue triage
- `route`: Route task through triage, ranking, security, and activation planning (also default when positional `TASK_WORDS` are passed)
- `find`: Find and rank skills across local and remote registries
- `inspect <SKILL_ID>`: Inspect a skill across local, installed, and SQLite (`--db`) catalogues, running `TrustScanner` and canonical directory SHA-256 verification if present on disk (exits non-zero if missing)
- `sync-catalog`: Synchronize skills directory catalog
- `index`: Index local and JSON skills into SQLite FTS5 catalogue (`--rebuild`)
- `search`: Search SQLite FTS5 catalogue with bounded hybrid/neural reranking (`--ngram`, `--neural`)
- `catalog-stats`: Show SQLite catalogue and index statistics
- `model-info`: Show local ONNX embedding model configuration and status
- `model-verify`: Verify local ONNX model manifest and SHA-256 checksum
- `model-install`: Install local ONNX model and vocab after SHA-256 verification
- `install-skill`: Install skill from upstream repository (**dry-run by default** unless `--execute` is passed)
- `remove-skill --skill <ID> [--dry-run | --yes]` (alias `uninstall-skill`): Transactionally remove an installed skill from `.installed-skills.json` and its validated workspace subdirectory via `skill-lifecycle` (`fd-lock`, `.skill-router-tx.json` staging/rollback, symlink boundary checks; prompts `[y/N]` on interactive TTYs and requires `--yes` or `--dry-run` in non-interactive mode)
- `list-skills`: List installed skills from `.installed-skills.json`
- `verify-skills`: Verify cryptographic integrity of installed skills
- `recover`: Run `.skill-router-tx.json` lifecycle crash recovery explicitly and report before/after journal status
- `check-updates` (alias `update-skills`): Read-only upstream update check
- `doctor`: Run non-destructive workspace, catalogue, lifecycle, and ONNX runtime diagnostics
- `config`: Validate or display unified `skill-router.config.json` configuration (`validate`, `show`)
- `launch`: Execute an authorized external runtime or bundle (requires `allowExternalExecution` + `--authorize`)

### Minimal End-to-End Example
```bash
# 1. Triage a task
cargo run -q -p skill-router -- sort "Optimize Postgres query latency" --json

# 2. Route end-to-end offline
cargo run -q -p skill-router -- route "Optimize Postgres query latency" --no-network --json

# 3. Search local skills
cargo run -q -p skill-router -- find "postgres" --limit 5 --json
```

---

## 8. Configuration and Data Management

- **CLI Executable:** `skill-router` (installed via `cargo install` into `~/.cargo/bin/` or built under `target/release/`).
- **Skill Catalogue Directories:** `skills/community/<skill-id>/SKILL.md` and `skills/core/<skill-id>/SKILL.md` (`3,241` tracked skills).
- **Authoritative Skill Discovery Index:** [router.md](router.md) (`3,241` indexed skills; regenerated via `node scripts/router-index.mjs --generate` and validated via `npm run verify:router`).
- **SQLite Database & Runtime Cache:** `catalog/skills.db` (SQLite WAL + FTS5 + cached `skill_embeddings`) and `catalog/skillsdirectory-index.json`.
- **ONNX Model Directory (Optional):** `.skill-router/models/<model-id>/` (or `SKILL_ROUTER_MODEL_DIR`), populated only via explicit `model-install` with SHA-256 verification.
- **Installed Skills & Transaction State:** `.agents/skills/<skill>/`, `.installed-skills.json` (ledger), `<ledger>.lock` (advisory lock), and `.skill-router-tx.json` (crash-recovery intent).
- **User Configuration (Environment Variables — see [.env.example](.env.example)):**
  - `ORT_DYLIB_PATH`: Path to ONNX Runtime shared library (`ort` `load-dynamic`).
  - `SKILL_ROUTER_MODEL_DIR`: Override local ONNX model storage directory.
  - `SKILL_ROUTER_LOCK_TIMEOUT_MS`: Override advisory lock acquisition timeout (default `10000 ms`).
  - `SKILL_ROUTER_GITHUB_API_BASE`: Override GitHub API base URL (used in tests/mirrors).
  - `SKILL_ROUTER_GITHUB_RAW_BASE`: Override GitHub raw content base URL (used in tests/mirrors).
  - `GITHUB_TOKEN`: Optional GitHub personal access token for higher API rate limits.
  - `NO_COLOR`: Disable ANSI colors in human-readable CLI output.

---

## 9. Performance and Evaluation

### Bounded Cold ONNX Indexing (V0.5 M2)
Measured on Windows 11 (`AMD Ryzen 7 250`, `23.31 GB RAM`, `rustc 1.100.0`, `onnxruntime-1.29.0`, `all-MiniLM-L6-v2`, `3,242` skills, clean cold cache; see [m2-comparison.md](docs/release/v0.5/evidence/m2-comparison.md)):

| Metric | M0 Baseline (`batch=64`, fixed `seq_len=256`) | M2 Bounded (`batch=16`, dynamic `seq_len`) | Delta |
|---|---|---|---|
| **Peak RSS** | `1,114.54 MB` | **`173.21 MB`** | **`-84.5%`** (Budget: `<= 512 MB`) |
| **Cold Embedding + SQLite Persistence** | `426.8 s` | **`73.83 s`** | **`5.78x` faster** |
| **Throughput** | `7.60 texts/s` | **`43.91 texts/s`** | **`+478%`** |
| **SQLite DB Size** | `10,842,112 bytes` | `9,523,200 bytes` | `-1,318,912 bytes` |
| **Cold / Warm P50 Single Query** | `132.70 ms` / `123.04 ms` | `6.73 ms` / `5.78 ms` | `19.72x` / `21.29x` faster |

### Retrieval Evaluation (Provisional — `V0.5-AC-08: NOT VERIFIED`)
- **Dataset:** `benchmarks/v0.5/real_queries_v3.json` (`SHA-256: 57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`)
- **Splits:** `96` total queries — `60` `tune` (`57` positive, `3` negative) and `36` held-out `eval` (`33` positive, `3` negative).
- **Held-out `eval` (`36` queries, `mean ± 1.96 * std_err`, provisional author-curated labels; see [m3-retrieval-eval.md](docs/release/v0.5/evidence/m3-retrieval-eval.md)):**
  - `bm25`: `MRR@10 = 0.464 ± 0.135`, `Rec@10 = 0.551 ± 0.128`, `nDCG@10 = 0.428 ± 0.106`, `P50 = 12.21 ms`
  - `neural_only`: `MRR@10 = 0.735 ± 0.111`, `Rec@10 = 0.874 ± 0.073`, `nDCG@10 = 0.742 ± 0.082`, `P50 = 21.80 ms`
  - `calibrated_w065`: `MRR@10 = 0.659 ± 0.114`, `Rec@10 = 0.793 ± 0.095`, `nDCG@10 = 0.661 ± 0.085`, `P50 = 22.15 ms`

> **Important:** These retrieval metrics are **provisional** on an author-curated dataset and **must not** be presented as independently human-validated until `V0.5-AC-08` is completed using `benchmarks/v0.5/annotation_package/` (`v1.3.0`). A single reviewer can run `score_annotations.py --mode single --reviewer-single <csv>` to produce `single-reviewer-provisional` summaries, which intentionally suppress inter-rater agreement, keep `V0.5-AC-08: NOT VERIFIED`, and hard-block `human-audited-v3` promotion.

---

## 10. Reliability and Lifecycle Guarantees

- **Tested Guarantees:**
  - Cross-process advisory locking (`fd-lock`) serializes ledger mutations with a bounded `10 s` timeout and coordinates `verify_skills` reads.
  - `.skill-router-tx.json` (`Prepared` / `Committed` / `RolledBack`) + `recover()` restores backups on interrupted replacements, preserves journals/backups on incomplete rollbacks, and uses `path_exists_no_follow` / `remove_path_any` to restore dangling symlinks and Windows directory symlinks safely.
- **Explicit Boundaries (Not Claimed):**
  - Advisory locks apply to `InstalledTracker` callers; external tools modifying `.agents/skills/` directly bypass coordination.
  - `sync_parent_dir` runs on Unix (`#[cfg(unix)]`) and is a no-op on Windows. Full hardware power-loss atomicity across arbitrary directory renames and JSON ledger files is not claimed.
  - `V0.5-AC-08` independent multi-reviewer annotation remains `NOT VERIFIED — DEFERRED`.

---

## 11. Testing and CI

CI (`.github/workflows/test.yml`) runs across `ubuntu-latest`, `macos-latest`, and `windows-latest`:
- `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p skill-router-skill-ranking --features onnx` and `cargo check -p skill-router --features onnx`
- `node scripts/parity-harness.mjs` (`RUST-AC-16`)
- `cargo bench -p skill-router-core --bench router_benchmarks -- --enforce-thresholds` (`RUST-AC-17`)
- `npm run test:legacy-archive` on Node 20 and Node 22 (`tests/legacy-v0.2-reference/`)
- `npm run verify:router` and `npm run test:router` (validates [router.md](router.md) skill index synchronization, metadata completeness, and drift detection)
- `Linux Strict Network-Isolated Offline ONNX Test` (runs inside an isolated Linux network namespace)
- `Optional Live ONNX Model Verification` (manual `workflow_dispatch` only; skipped on push/PR)

Local annotation package validation (not run in `.github/workflows/test.yml`):
- `python benchmarks/v0.5/annotation_package/validate_package.py` and `python -m unittest discover -s benchmarks/v0.5/annotation_package -p "test_*.py" -v` (or `python benchmarks/v0.5/annotation_package/test_annotation_pipeline.py -v`)
- Single-reviewer provisional scoring (`review_status = "single-reviewer-provisional"`, `V0.5-AC-08: NOT VERIFIED`): `python benchmarks/v0.5/annotation_package/score_annotations.py --mode single --reviewer-single <submission.csv> --out-dir <out>`

---

## 12. Release Status and Roadmap

- **V0.2 (`v0.2.0`):** Node.js prototype — retired and archived under `tests/legacy-v0.2-reference/`.
- **V0.3:** 13-crate Rust core workspace, parity harness, and enforced benchmark thresholds.
- **V0.4 (`c1ba5f82`):** SQLite FTS5 catalogue and optional local ONNX embeddings.
- **V0.5 (Merged to `main` via PR #6 `e29d41b8` and PR #7 `7e6c8cd9`):** Lifecycle locking/recovery, dangling-symlink rollback fix, bounded `173.21 MB` cold ONNX indexing, and `96`-query evaluation. **`v0.5.0` is NOT tagged**; **`V0.5-AC-08` remains `NOT VERIFIED`**.
- **V0.6 (Merged to `main`):** Absolute retrieval confidence calibration, rank-1 out-of-domain abstention, and full-corpus offline ONNX evaluation (`100%` negative abstention, `0%` positive false abstention on `real_queries_v3.json`; provisional pending expanded negative-query set).
- **V1 Release Candidate (`v1.0.0-rc.1`):** All 13 workspace crates published to [crates.io](https://crates.io/crates/skill-router/1.0.0-rc.1) with `skill-router` as the single user-facing CLI/library entrypoint, verified via clean external `cargo install skill-router --version 1.0.0-rc.1`, and tagged as a [GitHub Pre-release (`v1.0.0-rc.1`)](https://github.com/callmetechnophile/skills/releases/tag/v1.0.0-rc.1).

---

## 13. Contributing

1. Branch from `main`, keep changes focused, and run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `cargo test --workspace`.
2. Do not modify `benchmarks/v0.5/real_queries_v3.json` or tune parameters on the `eval` split.
3. Open a pull request against `main` and ensure all required CI checks pass before review.

---

## 14. Security and Responsible Use

Skill Router treats all third-party skills as untrusted input:
- `TrustScanner` blocks prompt injection / instruction overrides, credential exfiltration, destructive shell commands, and obfuscated download-and-execute patterns.
- `skill-router install-skill` runs in `--dry-run` mode by default and requires `--execute` for filesystem mutation; path traversal and blocked binary extensions are rejected fail-closed.
- No formal third-party security audit has been performed. Report security issues responsibly via GitHub Issues/Security Advisories on `callmetechnophile/skills`.

---

## 15. License and Acknowledgements

- **License:** `Apache-2.0` (`Cargo.toml`).
- **Key Open-Source Dependencies:** `rusqlite` (bundled SQLite FTS5), `ort` (ONNX Runtime bindings), `fd-lock`, `clap`, `tokio`, `sha2`, `serde`.
