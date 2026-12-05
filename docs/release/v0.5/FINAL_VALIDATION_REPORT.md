# Skill Router V0.5 — Final Validation Report

**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**Base Commit (`main`):** `c1ba5f828b4a83c36623d5bad91cce2a79b1998f`  
**Tracking Issue:** `https://github.com/callmetechnophile/skills/issues/5`  
**Pull Request:** `https://github.com/callmetechnophile/skills/pull/6`

---

## 1. Remediation Commits Implemented (Post-`a5c7dd79`)

1. `78116ed8` — `fix(v0.5): match FilesystemReplaceBackupRestore in replace_res fault injection` (**P0**)
2. `e27c337a` — `fix(v0.5): disambiguate same-hash reinstall tx_id and close Stage 8 TOCTOU gap` (**P1**)
3. `2682f9f2` — `fix(v0.5): harden lifecycle staging/backup cleanup, path guards, and kill crash tests` (**P2**)
4. `d039e3e1` — `fix(v0.5): surface cache read/batch errors, validate content_sha256, cap WordPiece word length, and reconcile M2/M3 docs` (**P1/P2**)
5. `70bc3c18` — `fix(v0.5): remediate CodeRabbit lifecycle findings (dir path guard, file backup cleanup, ro lock, post-publish sync, real kill test)` (**Major**)
6. Final CodeRabbit & doc remediation — Stage 8 TOCTOU deterministic barrier (`pause_before_stage8_lock_ready`/`resume`), `v05_cold_onnx_baseline` default `--out m2-cold-onnx-current.json` & macOS `getrusage`, `v05_retrieval_eval` `--enforce-live` guard & `grade > 0` filtering, and release doc reconciliation.

---

## 2. Local Validation Results (Windows 11, `rustc 1.100.0` GNU, `ORT_DYLIB_PATH` = `onnxruntime-1.29.0`)

- `cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu check --workspace`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu build --workspace`: **PASS**
- `cargo +stable-x86_64-pc-windows-gnu test --workspace`: **PASS** (`89` passed, `0` failed, `1` ignored requiring `--features onnx`; `3` new dangling-symlink tests pass on Unix and gracefully skip on Windows without Developer Mode)
  - `skill-lifecycle`: `32/32` unit + `1/1` `m0_concurrency_repro` + `5/5` `m1_durability_tests` (`38/38`)
  - `router-core`: `7/7`
  - `router-cli`: `5/5` (`cli_integration`) + `1/1` (`offline_onnx_integration`, `1` ignored) (`6/6`)
  - Remaining crates (`agent-orchestrator` `2`, `execution-engine` `2`, `issue-analyzer` `2`, `runtime-adapters` `1`, `skill-activation` `6`, `skill-discovery` `7`, `skill-ranking` `9`, `skill-registry` `3`, `skill-security` `3`, `task-intelligence` `3`): `38/38`
- `cargo +stable-x86_64-pc-windows-gnu test -p skill-ranking --features onnx`: **PASS** (`9/9` passed, `2` ignored without `--ignored`)
- `cargo +stable-x86_64-pc-windows-gnu test -p skill-ranking --features onnx -- test_dynamic_seq_len_batch_matches_single_embedding --ignored`: **PASS** (`1/1`)
- `cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration`: **PASS** (`1/1`, `1` ignored)
- `cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration -- --ignored`: **PASS** (`1/1`)
- `npm run test:legacy-archive` (`Node v22.22.3`): **PASS** (`33/33`)

---

## 3. Reproduced Performance & Retrieval Evidence

- **M2 Bounded Cold ONNX Benchmark** (`v05_cold_onnx_baseline --enforce-live --out m2-cold-onnx-bounded.json`, `3,242` skills, `all-MiniLM-L6-v2` @ `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, `onnxruntime-1.29.0`, Windows 11):
  - **Peak RSS:** `173.21 MB` (vs `1,114.54 MB` M0 baseline, `-84.5%`, budget `<= 512 MB`)
  - **Cold Embedding Compute:** `73,829.5 ms` (`73.8 s`, vs `426.8 s` M0, `5.78x` faster)
  - **Batch Throughput:** `43.91 texts/s` (vs `7.60 texts/s` M0)
  - **Cold / Warm P50 Single Query:** `6.73 ms` / `5.78 ms` (vs `132.70 ms` / `123.04 ms` M0)
- **M3 Retrieval Evaluation** (`v05_retrieval_eval --enforce-live` on `benchmarks/v0.5/real_queries_v3.json`, `96` queries: `60` `tune` / `36` `eval`, `SHA-256: 57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`):
  - Held-out `eval` (`36` queries, `mean ± 1.96 * std_err`):
    - `bm25`: `MRR@10=0.464 ± 0.135`, `Rec@10=0.551 ± 0.128`, `nDCG@10=0.428 ± 0.106`, `zero_hit=7`
    - `neural_only`: `MRR@10=0.735 ± 0.111`, `Rec@10=0.874 ± 0.073`, `nDCG@10=0.742 ± 0.082`, `zero_hit=0`
    - `calibrated_w065`: `MRR@10=0.659 ± 0.114`, `Rec@10=0.793 ± 0.095`, `nDCG@10=0.661 ± 0.085`, `zero_hit=1`

---

## 4. Known Limitations & Remaining Risks

1. **V0.5-AC-08 (Independent Blinded Human Annotation): `NOT VERIFIED`.** No external human annotators participated; `real_queries_v3.json` remains `provisional-author-curated-blinded-protocol-defined`.
2. **Negative-query confidence normalization:** Per-query min-max normalization still yields `0.7525–0.9473` `top1_score` on out-of-domain negative queries (deferred to V0.6).
3. **Platform/filesystem boundaries:** `sync_parent_dir` is a Unix-only `#[cfg(unix)]` operation (no-op on Windows), and full power-loss/cross-resource OS atomicity between directory renames and JSON ledger writes is not claimed.

---

## 5. Acceptance Criteria Matrix

| ID | Requirement | Status | Evidence |
|---|---|---|---|
| **V0.5-AC-01** | M0 baseline & audit | **PASS** | `m0_concurrency_repro.rs`, `m0-cold-onnx-baseline.json`, `M0_BASELINE_AUDIT.md` |
| **V0.5-AC-02** | Cross-process advisory locking | **PASS** | `skill-lifecycle/src/lib.rs`, `m0_concurrency_repro`, `m1_durability_tests` |
| **V0.5-AC-03** | Durable transaction intent & crash recovery | **PASS** | `Prepared`/`Committed`/`RolledBack` + 29 unit & 5 durability tests |
| **V0.5-AC-04** | Coordinated `verify_skills` & contention | **PASS** | `test_m1_lock_contention_timeout_and_process_kill_recovery` |
| **V0.5-AC-05** | Bounded cold ONNX indexing (`<= 512 MB`) | **PASS** | `m2-cold-onnx-bounded.json` (`173.21 MB` peak RSS, `43.91 texts/s`), `m2-comparison.md` |
| **V0.5-AC-06** | Expanded retrieval dataset & uncertainty | **PASS** | `real_queries_v3.json` (`SHA-256: 57d0e7f9...`), `m3-retrieval-eval.json` |
| **V0.5-AC-07** | Local & cross-platform CI gates | **PASS (local) / CI pending push** | Local suite passed; cross-platform CI run triggered on final commit |
| **V0.5-AC-08** | Independent blinded human annotation (`>=2` reviewers) | **NOT VERIFIED** | Protocol in `review_protocol.md`; no external reviewers participated |

---

## 6. Owner-Authorized Review Exception (PR #6 Only)

- **Sole Collaborator & Author:** `callmetechnophile` is the PR #6 author and sole repository collaborator; no independent human reviewer is available.
- **Explicit Owner Authorization:** On `2026-12-06`, the repository owner explicitly authorized merging PR #6 into `main` without an independent human approval as a **PR #6-only review-process exception** (not changing the repository's normal review policy).
- **Automated Review Evidence:** CodeRabbit automated reviews [`6205063360`](https://github.com/callmetechnophile/skills/pull/6#pullrequestreview-6205063360) and [`6205443973`](https://github.com/callmetechnophile/skills/pull/6#pullrequestreview-6205443973) are recorded strictly as **automated review evidence**, never as independent human approval.
- **Branch Protection:** `main` has no active branch-protection rulesets blocking an owner-authorized merge.
- **`V0.5-AC-08` Separation:** Engineering merges (PR #6 `e29d41b88ea494908c1b5bfb33b210d9f12da8e3` and follow-up PR #7 `7e6c8cd9c4d37457ada638e801335177dac92bb2`) proceeded under this exception while external blinded human annotation (`V0.5-AC-08`) remains **`NOT VERIFIED`**.

---

## 7. Post-Merge Follow-Up (PR #7), Annotation Package & Release Tagging Decision

- **PR #7 (`fix/v0.5-dangling-symlink-rollback` -> `main` @ `7e6c8cd9c4d37457ada638e801335177dac92bb2`):** Fixed dangling-symlink rollback/verification (`path_exists_no_follow` / `remove_path_any`) and added 3 regression tests. CI Run [`47566170022`](https://github.com/callmetechnophile/skills/actions/runs/47566170022) **PASS**; `CodeRabbit` check-run **PASS** (`3m59s`, 0 findings).
- **Workstream C (`benchmarks/v0.5/annotation_package/`, `v1.3.0`):** Built strictly partition-blind annotation package (`96` queries `Q001`–`Q096`, `532` candidate pairs from `union(provisional_relevant_pool, top3_ids across all 9 modes in m3-retrieval-eval.json)`, `seed = 20261206` kept private in `MANIFEST.json`), `ANNOTATOR_INSTRUCTIONS.md`, `reviewer/reviewer_a_template.csv`, `reviewer/reviewer_b_template.csv`, `reviewer/single_reviewer_template.csv`, `private/reconciliation_mapping.json`, fail-closed `score_annotations.py` (supporting two-reviewer `V0.5-AC-08` mode—rejecting missing/duplicate/invalid grades, requiring explicit adjudication with rationale/adjudicator/timestamp, reporting undefined $\kappa$/$\alpha$ as `null`—and single-reviewer provisional evaluation via `--mode single` / `--reviewer-single`, outputting `SINGLE_REVIEWER_SUMMARY.json` with `review_status = "single-reviewer-provisional"`, `ac08_status = "NOT VERIFIED"`, suppressed $\kappa$/$\alpha$, and hard-blocking promotion to `human-audited-v3` or synthetic fixture promotion), `validate_package.py`, and `17` unittest methods (`35` numbered cases) in `test_annotation_pipeline.py`. With only one human reviewer available, independent multi-reviewer validation remains outstanding (`V0.5-AC-08: NOT VERIFIED`).
- **Workstream D (V0.6 Retrieval Confidence):** Tracked out-of-domain negative-query confidence over-scoring (`0.7525–0.9473`) in [Issue #8](https://github.com/callmetechnophile/skills/issues/8) without altering V0.5 default retrieval behavior.
- **`v0.5.0` Tagging Decision (Case B):** **`v0.5.0` tag NOT created.** Engineering work is complete on `main`, but independent human annotation (`V0.5-AC-08`) remains unverified.
