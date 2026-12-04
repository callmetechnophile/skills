# Skill Router V0.5 — Progress Ledger

**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**Base:** `c1ba5f828b4a83c36623d5bad91cce2a79b1998f` (V0.4 squash merge)  
**Protocol:** Inspect → Measure → Specify → Implement → Fault-inject → Benchmark → Review → Record

## Iteration 0 — M0 Static Baseline Audit & Failure Model

- **Task:** `V0.5-M0-STATIC-AUDIT`
- **Status:** Static source/evidence audit complete; runtime reproduction pending.
- **Inspected:** `crates/skill-lifecycle/src/lib.rs`, lifecycle crate dependencies, V0.4 ONNX evidence JSON/Markdown, V0.4 acceptance criteria.
- **Findings:**
  - Lifecycle ledger read-modify-write operations have no cross-process advisory lock.
  - Expected prior content-hash validation is not atomic with the subsequent ledger write.
  - Atomic temp-file rename does not by itself prove parent-directory entry durability.
  - Install replacement precedes ledger commit; process termination bypasses the in-process rollback path.
  - Concurrent verification can race with directory replacement.
  - V0.4 cold 3,242-skill indexing peak RSS of 1,249.8 MB is only documented in Markdown from a prior run, not independently represented in the current JSON evidence.
  - Retrieval relevance labels remain provisional author-curated (64 queries; 22 eval, of which 20 are positive).
- **Artifacts created:**
  - `docs/release/v0.5/M0_BASELINE_AUDIT.md`
  - `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md`
- **Runtime tests:** Not executed in this environment. No reproduction claim.
- **M0 exit:** NOT MET. Need a reproducible multi-process lost-update test, cross-platform lock semantics decision, crash-point fault-injection harness, and cold ONNX RSS reproduction with complete hardware/software metadata.
- **Next task:** `V0.5-M0-RUNTIME-REPRO` — establish executable reproductions and reference measurements before implementing locking or memory optimization.


## Iteration 1 — M0 Runtime Reproduction & Exit Gate
- **Task:** `V0.5-M0-RUNTIME-REPRO`
- **Status:** **PASS** (M0 Exit Gate satisfied)
- **Artifacts created/updated:**
  - `crates/skill-lifecycle/tests/m0_concurrency_repro.rs`
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs`
  - `crates/router-core/Cargo.toml`
  - `docs/release/v0.5/evidence/m0-cold-onnx-baseline.json`
  - `docs/release/v0.5/M0_BASELINE_AUDIT.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`
- **Runtime evidence:**
  - `test_m0_repro_concurrent_ledger_lost_update`: Reproduced lost update across 2 independent processes (`1` surviving entry `["skill-B"]` out of `2`).
  - `v05_cold_onnx_baseline --enforce-live`: Reproduced cold 3,242-skill ONNX indexing (`426,758.7 ms`, `7.60 texts/s`, `peak_rss_mb = 1114.5 MB`, `rss_after_sqlite_index_mb = 171.8 MB`).
- **Next task:** `V0.5-M1-LOCKING` — implement cross-process advisory locking, durable transaction intent/recovery, and multi-process/crash-recovery tests in `skill-lifecycle`.


## Iteration 2 — M1 Lifecycle Concurrency & Durability
- **Task:** `V0.5-M1-LOCKING`
- **Status:** **PASS**
- **Files modified/created:**
  - `crates/skill-lifecycle/Cargo.toml` (`fd-lock = "4"`)
  - `crates/skill-lifecycle/src/lib.rs`
  - `crates/skill-lifecycle/tests/m0_concurrency_repro.rs`
  - `crates/skill-lifecycle/tests/m1_durability_tests.rs`
  - `docs/release/v0.5/LIFECYCLE_FAILURE_MODEL.md`
  - `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md`
- **Tests executed:** `cargo +stable-x86_64-pc-windows-gnu test -p skill-lifecycle` (`13/13` unit tests, `1/1` 4-process concurrency test, `3/3` M1 durability/crash/timeout/kill tests).
- **Next task:** `V0.5-M2-BOUNDED-RSS` — reduce cold 3,242-skill ONNX indexing peak RSS from `1,114.5 MB` to `<= 512 MB` via dynamic batch sequence padding + bounded batch size + streaming SQLite upserts.
