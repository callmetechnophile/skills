# Skill Router — Installation and Release Guide (V1-rc)

> **Release Status:** Workspace metadata is staged at `1.0.0-rc.1` for the V1 release candidate (`release/v1-candidate` / `feat/remediation-master`). **`v1.0.0-rc.1` is NOT yet tagged or published** (`git tag -l` contains only `v0.2.0`), and `V0.5-AC-08` (independent multi-reviewer blinded human annotation) remains explicitly **DEFERRED** on draft `PR #17`.

---

## 1. Source Installation

### Prerequisites
- **Rust Toolchain:** `stable` (`rust-version = "1.88"`, Edition `2021`, with `cargo`, `rustfmt`, and `clippy` per `rust-toolchain.toml`).
- **Git**
- **C Compiler Toolchain:** Required to compile bundled SQLite3 (`rusqlite` with `features = ["bundled"]`). No system SQLite installation is needed.
- **Windows Toolchain Requirement:** On Windows, the default `x86_64-pc-windows-msvc` target requires **Visual Studio C++ Build Tools** (`link.exe`). Alternatively, install and use the GNU target toolchain (`+stable-x86_64-pc-windows-gnu`), e.g.:
  ```powershell
  cargo +stable-x86_64-pc-windows-gnu build --release -p router-cli
  ```

### Install from Local Checkout or Git
```bash
# From a local clone
git clone https://github.com/callmetechnophile/skills.git
cd skills
cargo install --path crates/router-cli

# Or directly from GitHub
cargo install --git https://github.com/callmetechnophile/skills.git --package router-cli
# Upgrade CLI binary to latest main
cargo install --git https://github.com/callmetechnophile/skills.git --package router-cli --force

# Uninstall CLI binary (preserves .agents/skills/, .installed-skills.json, .skill-router/, and catalog/)
cargo uninstall router-cli
```

*(Note: `crates.io` publication has not occurred yet; do not use `cargo install router-cli` without `--git` or `--path`.)*

On Windows without MSVC `link.exe`:
```powershell
cargo +stable-x86_64-pc-windows-gnu install --path crates/router-cli
```

---

## 2. Planned GitHub Release Binary Distribution

`.github/workflows/release.yml` defines the automated release workflow (`workflow_dispatch` or `tags: ["v*"]`) to build `skill-router` release archives for:
- `x86_64-unknown-linux-gnu`
- `aarch64-apple-darwin`
- `x86_64-apple-darwin`
- `x86_64-pc-windows-msvc`

Each archive packages the `skill-router` binary together with `LICENSE`, `README.md`, `ARCHITECTURE.md`, and `CHANGELOG.md`, and the workflow generates and verifies `SHA256SUMS.txt`. Once a release tag is published, verify downloaded archives before extracting:
```bash
# Linux / macOS
sha256sum -c SHA256SUMS.txt

# Windows PowerShell
Get-FileHash .\skill-router-*.zip -Algorithm SHA256
```

*(Note: No V1 binary release is published yet; `v1.0.0-rc.1` remains untagged pending maintainer release approval, and `V0.5-AC-08` remains deferred. `aarch64-unknown-linux-gnu` is not yet in the CI release matrix.)*

---

## 3. Native ONNX Runtime & Local Model Staging Policy

Optional neural retrieval (`--features onnx`) uses `ort` (`load-dynamic`, CPU execution) and **never auto-downloads or bundles `.onnx` model weights** inside crates or release binaries.

1. **Provision ONNX Runtime Shared Library:**
   Set `ORT_DYLIB_PATH` to your platform's shared library (`libonnxruntime.so`, `libonnxruntime.dylib`, or `onnxruntime.dll`). CI pins `onnxruntime==1.24.4` on Linux (`linux-strict-offline-onnx` in `.github/workflows/test.yml`).
   ```bash
   export ORT_DYLIB_PATH=/path/to/libonnxruntime.so
   # Windows PowerShell:
   # $env:ORT_DYLIB_PATH = "C:\path\to\onnxruntime.dll"
   ```
2. **Build with ONNX Feature:**
   ```bash
   cargo build --release -p router-cli --features onnx
   ```
3. **Explicitly Stage & SHA-256-Verify the Pinned Model:**
   Default model: `sentence-transformers/all-MiniLM-L6-v2` (revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, `Apache-2.0`, `model.onnx` SHA-256 `6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`).
   ```bash
   ./target/release/skill-router model-install \
     --model-file ./model.onnx \
     --vocab-file ./vocab.txt \
     --sha256 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452 \
     --revision 1110a243fdf4706b3f48f1d95db1a4f5529b4d41 \
     --license Apache-2.0

   ./target/release/skill-router model-verify
   ```

---

## 4. Offline Operation & Deterministic Fallback

- **Strict Offline Mode:** Pass `--no-network` to any `skill-router` command to disable all upstream GitHub/HTTP requests.
- **Deterministic BM25 Fallback:** If `--features onnx` is not compiled, `ORT_DYLIB_PATH` is unset/missing, or the local model fails SHA-256/manifest verification, `HybridRetrievalBackend` deterministically falls back to SQLite FTS5 + BM25 lexical ranking (`fallback_used = true`, `fallback_reason` recorded in JSON output).

---

## 5. Upgrade, Lifecycle, and Rollback Guidance

Skill Router is a **strictly CLI-only architecture** (no GUI or web dashboard; `OPT-03` TUI remains deferred), exposing all 18 subcommands through `skill-router` (with `IsTerminal` + `NO_COLOR` TTY/plain-pipe styling and `--json` output).

- **Runtime Resource Layout:**
  1. **CLI Executable:** `~/.cargo/bin/skill-router` (or `target/release/skill-router`).
  2. **Skill Catalogue:** `skills/core/` and `skills/community/` (`3,241` tracked skills) + `router.md`.
  3. **SQLite Database & Runtime Cache:** `catalog/skills.db` (FTS5 + cached `skill_embeddings`) and `catalog/skillsdirectory-index.json`.
  4. **ONNX Model (Optional):** `.skill-router/models/<model-id>/` (or `SKILL_ROUTER_MODEL_DIR`).
  5. **User Configuration:** Environment variables (`ORT_DYLIB_PATH`, `SKILL_ROUTER_MODEL_DIR`, `SKILL_ROUTER_LOCK_TIMEOUT_MS`, `SKILL_ROUTER_GITHUB_API_BASE`, `SKILL_ROUTER_GITHUB_RAW_BASE`, `SKILL_ROUTER_REGISTRY_URL`, `GITHUB_TOKEN`, `NO_COLOR`) and `--root` / `--agent` / `--no-network` flags.
  6. **Installed Skill Directories & Lifecycle State:** `.agents/skills/<skill>/`, `.installed-skills.json`, `<ledger>.lock`, and `.skill-router-tx.json` (`Prepared` / `Committed` / `RolledBack`). Uninstalling `router-cli` via `cargo uninstall` never deletes user skill data or configuration. To roll back the CLI binary itself, re-install a prior tag with `cargo install --git https://github.com/callmetechnophile/skills.git --tag <prev-tag> --package router-cli --force` or restore the prior release archive binary.
- **Filesystem Boundary Hardening:** Uninstall backup staging (`uninstall_skill`) validates ancestor containment and stages `.remove-backup.<tx_id>` in the validated parent directory (#14), `inspect` validates `SKILL.md` symlink containment within the canonical workspace root, and `remove-skill --dry-run` enforces the same `plan_uninstall` validation rules as actual removal (#15). `V0.5-AC-08` remains `NOT VERIFIED — DEFERRED`.
- **Pre/Post-Upgrade Verification & Diagnostics:**
  ```bash
  skill-router doctor
  skill-router inspect <skill_id>
  skill-router verify-skills
  skill-router check-updates
  ```
- **Safe Removal & Crash Recovery:**
  - Remove an installed skill cleanly with `skill-router remove-skill --skill <id> --dry-run` (or `--yes` in non-interactive scripts; alias `uninstall-skill`).
  - Run `skill-router recover` explicitly (or invoke any lifecycle command) to restore backups for uncommitted `Prepared` transactions or finish cleanup for `Committed` transactions without blessing unverified content (`path_exists_no_follow` / `remove_path_any` safely handle dangling symlinks and Windows directory symlinks).
- **Platform Boundary:** Parent-directory `sync_all` runs on Unix (`#[cfg(unix)]`) and is a no-op on Windows. Full hardware power-loss atomicity across arbitrary directory renames and JSON ledger files is not claimed.

---

## 6. Crate Publication Policy

- **Public Library Candidates (metadata configured):** `skill-registry`, `skill-discovery`, `skill-ranking`, `skill-security`, `router-core`, `router-cli`.
- **Internal Implementation Crates (`publish = false`):** `task-intelligence`, `issue-analyzer`, `agent-orchestrator`, `runtime-adapters`, `skill-activation`, `skill-lifecycle`, `execution-engine`.
- **Publication Constraint:** Because `router-core` and `router-cli` depend on `publish = false` internal crates (and `skill-ranking` carries an optional prerelease `ort` dependency), `router-core` and `router-cli` cannot be published to crates.io unless those internal crates are also published (or inlined/refactored). Until then, distribute via `cargo install --path` / `cargo install --git` and GitHub Releases.
