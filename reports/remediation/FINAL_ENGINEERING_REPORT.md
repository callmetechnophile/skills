# Final Engineering Report — Skill Router Remediation (`feat/remediation-master`)

## 1. Initial Repository State
- **`main` SHA:** `ec02cd13cb36477e5f3e537d003ed1fa1eef3059` (untouched; CI Run `47624771311` `success`)
- **Open PRs:**
  - **PR #17** (`release/v0.5-ac08-qualification` @ `e0e28a1c`, Draft): V0.5-AC-08 recruitment alignment & SHA-256 verification.
  - **PR #18** (`feat/v0.6-confidence-abstention` @ `f8a67d9f`, Ready): V0.6 absolute confidence calibration, rank-1 abstention, full-corpus offline ONNX eval (`47630549887` `success`).
- **Open Issues:** `#3`, `#8`. **Release Tags:** `v0.2.0` (`v0.5.0` not created).
- **Remediation Branch:** `feat/remediation-master` (branched from `feat/v0.6-confidence-abstention` @ `f8a67d9f`).

## 2. Defects Confirmed
See [INITIAL_AUDIT.md](INITIAL_AUDIT.md) and [REMEDIATION_LEDGER.md](REMEDIATION_LEDGER.md):
- `SEC-01` / `SEC-02`: Fork-bomb `\b:` bug, order-dependent exfiltration / false positives, missing Python/JS/PowerShell obfuscation/pipe rules, hardcoded `"unpinned"` commit SHA, `SkillRouter::route` scanning only `SKILL.md` and ignoring ledger `RESTRICTED` status, `record_installation` accepting `UNSCANNED`/`SCANNING`.
- `LIFE-01` / `LIFE-02`: Missing `validate_ancestor_containment` in `install_skill_impl` and `TxOperation::Install` recovery; missing Windows reserved name / illegal char rejection in `validate_relative_dir_path`; dangling symlink returning `Io(NotFound)` instead of `InvalidPath`.
- `EMB-01` / `EMB-02`: `model_revision` absent from embedding cache key; empty `content_sha256` bypassing invalidation; missing finite/dimension checks on cache read; `.zip()` silently truncating mismatched `embed_batch` output.
- `CAT-01`: `index_metadata.doc_count` stale after `delete`/`upsert`/`remove_records`; `sanitize_fts_query` stripping Unicode/1-char tokens; malformed `supported_agents_json` silently becoming `None` (`0.9` compat).
- `RET-01` / `NET-01`: `NaN`/`Inf` parameter propagation; `limit == 0` non-abstention; duplicate `candidates` skewing BM25/RRF; `SkillRouter::route` bypassing `--no-network`; `install-skill --execute` & `check-updates` ignoring `SKILL_ROUTER_GITHUB_API_BASE`; `sync_catalog --no-network --reset` mutating local index; stale `0.3.2` `User-Agent`.
- `CI-01` / `DOC-01`: Missing `permissions: contents: read` in `test.yml`; missing binary smoke test in `release.yml`; `README.md` `ort` version mismatch (`2.0.0-rc.15` vs `2.0.0-rc.10`) and stale V0.6 status.

## 3. Fixes Implemented
- **Security (`SEC-01`, `SEC-02`):** Fixed `SEC-DESTRUCT-001`, `SEC-EXFIL-001/002`, `SEC-OBFUSC-001`, `SEC-PIPE-001`; added `TrustScanner::scan_with_commit`; added `SkillRouter::scan_supporting_files_into` and monotonic ledger trust escalation in `route()`; enforced `APPROVED`/`RESTRICTED` allowlist in `record_installation`.
- **Lifecycle (`LIFE-01`, `LIFE-02`):** Enforced `validate_ancestor_containment` in `install_skill_impl` (pre-lock and under lock) and `TxOperation::Install` recovery; added Windows reserved name (including trailing spaces/dots) and illegal char validation to `validate_relative_dir_path` and Stage 1 of `install_skill_impl`; mapped dangling ancestor symlink errors to `InvalidPath`.
- **Embeddings & Catalogue (`EMB-01`, `EMB-02`, `CAT-01`):** Added `EmbeddingProvider::model_revision()` and `model_id@model_revision` cache keying; enforced non-empty `content_sha256`, `dims`, and `is_finite()` validation on read; added per-item fallback on `embed_batch` length mismatch; updated `doc_count` on `delete`/`upsert`/`remove_records`; enabled Unicode + 1-char FTS5 queries; mapped malformed `supported_agents_json` to `Some(vec![])` (`LIMITED`).
- **Retrieval, Network, CI & Docs (`RET-01`, `NET-01`, `CI-01`, `DOC-01`):** Added `is_finite()` guards on `neural_weight`/`rrf_k`, `limit == 0` abstention, candidate deduplication, `--no-network` enforcement in `SkillRouter::new`/`route`, `SKILL_ROUTER_GITHUB_API_BASE` support in `install-skill --execute` and `check-updates`, `test.yml` `contents: read`, `release.yml` binary smoke tests, and `README.md`/`AGENTS.md` reconciliation.

## 4. Files Modified
- `crates/skill-security/src/lib.rs`
- `crates/skill-lifecycle/src/lib.rs`
- `crates/skill-ranking/src/embedding_provider.rs`, `crates/skill-ranking/src/retrieval_backend.rs`
- `crates/skill-discovery/src/lib.rs`, `crates/skill-discovery/src/sqlite_store.rs`
- `crates/router-core/src/lib.rs`
- `crates/router-cli/src/main.rs`
- `.github/workflows/test.yml`, `.github/workflows/release.yml`
- `README.md`, `AGENTS.md`
- `reports/remediation/*`

## 5. Regression Tests Added
- `skill-security`: `test_fork_bomb_exfil_obfuscation_pipe_and_false_positives`
- `skill-discovery`: `test_sqlite_embedding_cache_corruption_doc_count_unicode_and_agents`
- `skill-ranking`: `test_v06_15`–`test_v06_17` (`NaN`/`Inf` params, `limit == 0`, `Some(vec![])` fail-closed, candidate deduplication, rank-1 abstention gate)
- `router-cli`: `test_cli_v06_search_abstention_and_confidence_json`

## 6. Exact Commands Executed (Post-Final-Edit)
```powershell
cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check
cargo +stable-x86_64-pc-windows-gnu check --workspace --all-targets --locked
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo +stable-x86_64-pc-windows-gnu doc --workspace --no-deps --locked
cargo +stable-x86_64-pc-windows-gnu build --workspace --locked
cargo +stable-x86_64-pc-windows-gnu test --workspace --locked
node scripts/parity-harness.mjs --rust-bin target/debug/skill-router.exe
npm run verify:router
npm run test:router
npm run test:legacy-archive
cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench router_benchmarks -- --enforce-thresholds
```

## 7. Test Results
- `cargo fmt --check`, `check`, `clippy --all-features -D warnings`, `doc`, `build`: **PASS** (`0` warnings/errors).
- `cargo test --workspace --locked`: **PASS** across all 13 crates (`skill-lifecycle` `42/42` + `m0`/`m1` suites, `skill-security` `4/4`, `skill-discovery` `8/8`, `skill-ranking` `27/27`, `router-core` `7/7`, `cli_integration` `12/12`, `offline_onnx_integration` `1` passed / `1` ignored locally).
- `parity-harness.mjs`: **PASS** (`7/7`). `verify:router`: **PASS** (`3,241` skills). `test:router`: **PASS** (`7/7`). `test:legacy-archive`: **PASS** (`33/33`).

## 8. Benchmark Results
- `router_benchmarks --enforce-thresholds` (post-final-edit): Cold-start `P50 = 0.061 ms`, `P95 = 0.160 ms`, `P99 = 0.430 ms`; BM25 10k `P50 = 6.159 ms`, `P95 = 8.401 ms`, `P99 = 10.060 ms` (**PASS**).
- `v06_confidence_eval` (`3,241` skills, Linux CI `47629814719`): `peak_rss_mb = 220.96 MB`, `embedding_compute_ms = 40312.06 ms`, `neural_only`/`hybrid_calibrated` `100%` negative abstention (`0%` FP), `0.00%` positive false abstention.

## 9. Security Findings & 10. Independent Review Findings
- Independent code review (`7ddeac8c`) identified: (1) `Some(vec![])` `COMPATIBLE` vs fail-closed contradiction in `retrieval_backend.rs`, (2) non-monotonic ledger trust overwrite in `router-core`, and (3) trailing space/dot in Windows reserved names & allowlist in `record_installation`. All 3 were fixed and re-verified.

## 11. Open PR and Issue Impact
- `main` (`ec02cd13`), PR #17 (Draft), and PR #18 (`f8a67d9f`) remain intact and unmerged; Issues `#3` and `#8` remain open.

## 12. Unresolved Defects / 13. Blocked Human Validation / 14. Deferred Scope
- **Blocked:** `V0.5-AC-08` (`0/532` independent human annotations; PR #17 awaiting `>= 2` independent human reviewers).
- **Deferred:** `RET-02` Unicode tokenization in `LexicalMatcher`/`WordPieceTokenizer`; `CLI-01` (`doctor` exit code); `100k`-skill scale testing; `cargo-audit`/`cargo-deny` CI integration; `actions/*` 40-char SHA pinning; expanded negative-query evaluation set.

## 15. Release Readiness Assessment

| Area | Status | Evidence |
|---|---|---|
| Security | **PASS** | `skill-security` `4/4`, `router-core` supporting-file/monotonic ledger checks, review `7ddeac8c` |
| Lifecycle | **PASS** | `skill-lifecycle` `42/42`, `m0`/`m1` suites, review `7ddeac8c` |
| Retrieval | **PASS** | `skill-ranking` `27/27`, `v06-confidence-eval-onnx.json` (`100%` neg abstention) |
| Embeddings | **PASS** | `model_id@model_revision` cache key, `NaN`/dim checks, `offline_onnx_integration` |
| Catalogue | **PASS** | `skill-discovery` `8/8` (`doc_count`, Unicode FTS5, corrupt cache rejection) |
| Router/CLI | **PASS** | `cli_integration` `12/12`, `parity-harness.mjs` `7/7`, `--no-network` enforcement |
| Performance | **PASS** | `router_benchmarks` (`0.061 ms` / `6.159 ms`), `v06_confidence_eval` (`220.96 MB` RSS) |
| CI | **PASS** | CI Run `47630549887` (`ubuntu`/`macos`/`windows` + `offline-onnx` + `RUST-AC-17`) |
| Release | **NOT READY** | Gated on `V0.5-AC-08` independent human review; `v0.5.0` tag not created |
| AC-08 | **NOT VERIFIED** | PR #17 (`release/v0.5-ac08-qualification`): `0/532` human annotations submitted |
