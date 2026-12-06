# Final Engineering Report — Skill Router V1 Release Candidate (`1.0.0-rc.1`)

## 1. Executive Summary
All feasible **P0, P1, and P2** engineering, security, lifecycle, retrieval, Unicode, database, CLI, supply-chain, CI/CD, and documentation tasks have been completed, independently reviewed (`Agent 11`), and verified on `release/v1-candidate` for integration into `feat/remediation-master`.

- **Engineering Completion:** **PASS**
- **Release-Candidate Verification:** **PASS** (`136/136` Rust tests passed, `1` local-model ONNX test ignored; `7/7` parity; `7/7` router index; `33/33` legacy archive; `17/17` Python annotation pipeline; enforced `RUST-AC-17` benchmarks pass)
- **External Human Acceptance (`V0.5-AC-08`):** **DEFERRED** (`PR #17` untouched)
- **Public Release / Tagging:** **NOT YET PUBLISHED** (awaiting maintainer PR merge & tag authorization)

## 2. Summary of Defects Fixed & Enhancements Implemented
- **Security (`fix(security)`):** Expanded `SEC-DESTRUCT-001`, `SEC-OBFUSC-001`, `SEC-PIPE-001`; surfaced `commitSha` on `SkillActivationRecord`; added adversarial + false-positive + evasion-limit regression tests.
- **Lifecycle (`fix(lifecycle)`):** Added ancestor containment for `RolledBack` & `Install` recovery (`staging_rel`, `backup_rel`, `dest_rel`), enforced `APPROVED`/`RESTRICTED` allowlist in `commit_verified_ledger_record_unlocked`, rejected trailing space/dot Windows segments and reserved device names during install, and mapped HTTP 429/403 rate limits in `fetch_skill_file_bytes`.
- **Retrieval & Unicode (`fix(retrieval)`):** Implemented Unicode alphanumeric + combining-mark/joiner tokenization in `LexicalMatcher`, UTF-8-safe char-window n-grams + short-query sizing in `EmbeddingMatcher`, Latin accent folding + Unicode handling in `WordPieceTokenizer`, NaN/Inf weight sanitization + `id` tie-breaking in `HybridRanker`, and non-finite checks in `cosine_similarity_unit`.
- **Catalogue (`fix(catalogue)`):** Eliminated N+1 tag loading in `list_paginated`, enforced `ORDER BY tag ASC` in `group_concat`, validated `upsert_embeddings_batch` / `get_embeddings_for_ids`, preserved single-char FTS tokens, and normalized FTS tags.
- **Network & CLI (`fix(network)`, `fix(cli)`):** Propagated `no_network` and `.installed-skills.json` ledger path to `SkillRouter.tracker`, added `SKILL_ROUTER_REGISTRY_URL` + timeout mapping, removed duplicate `--no-network` on `route`, added `--neural`/`--no-neural` `conflicts_with`, used `Cli::command().print_help()` on empty args, and emitted clean JSON errors under `--json`.
- **CI/CD & Supply Chain (`ci(supply-chain)`, `ci(release)`):** Added `deny.toml`, `supply-chain-audit` CI job (`cargo-audit`, `cargo-deny`, `dependency-review-action`, secret scan), pinned all actions to 40-char SHAs, enforced `--locked` and `--all-features`, enabled `aarch64-apple-darwin` smoke tests, and added archive/perm/`CHANGELOG.md`/`SHA256SUMS.txt` verification in `release.yml`.
- **Docs (`docs(release)`):** Resolved stale `0.5.0-rc.1` refs in `AGENTS.md` and `INSTALLATION_AND_RELEASE_GUIDE.md`, and produced the complete V1 deliverable suite (`REMEDIATION_LEDGER.md`, `AGENT_OWNERSHIP.md`, `REVIEW_FINDINGS.md`, `TEST_EVIDENCE.md`, `BLOCKERS.md`, `FINAL_ACCEPTANCE_MATRIX.md`, `SECURITY_REVIEW.md`, `SUPPLY_CHAIN_AUDIT.md`, `PERFORMANCE_RESULTS.md`, `INSTALLATION_VALIDATION.md`, `KNOWN_LIMITATIONS.md`, `RELEASE_READINESS.md`).

## 3. Independent Review & Verification
All `Agent 11` (`732f1fc3`) findings (`2 HIGH`, `1 MEDIUM`, `2 LOW`) were resolved and re-verified in `task-7112` (exit `0`). See `TEST_EVIDENCE.md` and `REVIEW_FINDINGS.md` for full command outputs.
