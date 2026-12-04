# V0.5 M0 — Baseline Audit

**Status:** Static source audit complete; runtime reproduction pending  
**Base:** V0.4 merge commit `c1ba5f828b4a83c36623d5bad91cce2a79b1998f`  
**Audited source:** `crates/skill-lifecycle/src/lib.rs`, `crates/skill-lifecycle/Cargo.toml`, V0.4 ONNX evidence JSON/Markdown, and V0.4 acceptance criteria.

## 1. Lifecycle ledger: observed implementation

### Existing behavior

- `InstalledTracker::load_ledger` reads the JSON ledger and returns an empty schema-v1 ledger when the file is absent.
- Corrupt JSON is copied to a timestamped backup and returned as `LifecycleError::CorruptedLedger`.
- `save_ledger` serializes to a unique temporary file, writes and flushes it, calls `sync_all` on the temporary file, then renames it over the ledger path.
- `record_installation`, `remove_skill`, and `commit_verified_ledger_record` use read-modify-write operations over the ledger.
- `commit_verified_ledger_record` checks an expected prior content hash to detect some conflicting state changes.
- `install_skill_impl` stages and hashes content, moves an existing installation to a backup, renames staging into the destination, then commits the ledger. On an ordinary returned ledger error it attempts filesystem rollback.

### Confirmed gaps from source inspection

1. No cross-process advisory lock is acquired around ledger read-modify-write sequences.
2. The expected-prior-hash check is not a compare-and-swap: another process can write after the check and before `save_ledger`.
3. Two concurrent writers can both load the same ledger snapshot and the later rename can discard the earlier writer's unrelated update.
4. `save_ledger` syncs the temporary file but does not sync the parent directory after rename. The code therefore does not establish durable directory-entry persistence across power loss.
5. Installation mutates the skill directory before committing the ledger. Process termination between filesystem replacement and ledger commit bypasses the in-process rollback path.
6. The backup cleanup occurs after ledger commit. A process termination can leave a backup directory; recovery/garbage collection semantics are not specified in the audited code.
7. `verify_skills` reads ledger state and hashes directories without coordinating against concurrent install/remove operations. Its result can race with mutation.

These are code-inspection findings, not claims that a specific data-loss event has been reproduced.

## 2. Required lifecycle guarantees to decide in M0

The implementation must not promise a cross-resource atomic transaction between a normal filesystem and a JSON ledger. V0.5 must define a recoverable protocol and its observable states.

Minimum invariants to validate:
- A successful mutation has one committed ledger generation and a matching installed directory hash.
- A failed or interrupted mutation never silently overwrites an unrelated ledger update.
- A restart can identify and safely recover or quarantine incomplete staging/backup states.
- Concurrent mutations targeting the same skill serialize or fail with a deterministic conflict.
- Concurrent mutations targeting different skills do not lose each other's ledger records.
- Verification reports a stable snapshot or explicitly reports that concurrent mutation prevented a stable verification.

## 3. ONNX and indexing baseline: evidence available

The V0.4 evidence reports Windows x86_64, 16 logical CPUs, `ort-2.0.0-rc.15 (onnxruntime-1.29.0)`, model revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, and model SHA-256 `6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`.

| Workload | Peak / observed RSS | Evidence status |
|---|---:|---|
| After model load / single query | 165.9 MB | Recorded in JSON |
| Batch evaluation, batch size 64 | 782.1 MB | Recorded in JSON |
| Cold 3,242-skill embedding + SQLite indexing | 1,249.8 MB | Mentioned in Markdown from prior run `c4a976d6`; not a field in current JSON |

Other recorded values include 658.0 ms model/session initialization, 125.3 ms cold single-query inference, 120.4 ms warm single-query P50, and 7.40 texts/s batch throughput.

### Reproduction limitations

- The 1,249.8 MB observation is not independently represented in the current machine-readable evidence JSON.
- The Markdown gives CPU logical count and runtime versions but does not provide a complete hardware inventory, physical RAM, exact process measurement method, OS build, or a reproducible cold-run artifact for `c4a976d6`.
- The recorded `embedding_compute_ms` for the real-repository dataset in the latest JSON is effectively zero because cached embeddings were read; this is not a cold-embedding measurement.
- The 782.1 MB batch-evaluation peak and 1,249.8 MB cold indexing peak are different workloads and must remain separate.

No memory target should be selected until the cold workload is reproduced with process-level peak RSS and full environment metadata.

## 4. Retrieval evaluation baseline

- Dataset: `benchmarks/v0.4/real_queries.json`
- SHA-256: `b9608d79a763c131f1a6bcc3bea258dcc13cb5606125f62ed2399c0da14e4af7`
- 64 total queries: 42 tune (40 positive, 2 negative) and 22 held-out eval (20 positive, 2 negative).
- Status: provisional, author-curated, not independently multi-annotator reviewed.
- Held-out neural-only results: MRR@10 0.735, Recall@10 0.817, nDCG@10 0.710.

The held-out set has only 20 positive queries. These numbers are descriptive for this dataset, not evidence of broad generalization. Do not tune against the eval split.

## 5. M0 work remaining

1. Re-run the lifecycle test suite and add a reproducible multi-process lost-update reproducer before choosing a locking design.
2. Define platform-specific lock semantics for Linux, macOS, and Windows; evaluate stale-lock/process-crash behavior.
3. Build a crash-point matrix for install, replace, ledger commit, rollback, and backup cleanup.
4. Reproduce the cold 3,242-skill ONNX indexing workload from a clean cache, recording peak RSS, CPU, RAM, OS build, runtime, model, batch size, and commit.
5. Store the cold-run result as machine-readable JSON and separate it from warm-cache evaluation.
6. Audit evaluation annotation provenance and prepare a blinded independent review protocol.

**M0 exit is not met.** No V0.5 runtime changes are authorized by this audit alone.
