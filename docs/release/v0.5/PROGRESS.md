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
