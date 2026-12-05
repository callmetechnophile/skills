# V0.5 Indexing and Resource Final Audit

- **Auditor:** Agent 3 — Indexing and Resource Auditor (`@indexing-auditor`)
- **Branch / Commit:** `feat/v0.5-reliability-resource-efficiency` (`a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`)
- **Scope:**
  - `crates/skill-ranking/src/embedding_provider.rs`
  - `crates/skill-ranking/src/retrieval_backend.rs`
  - `crates/router-core/src/lib.rs` (`search_catalogue`, `persist_embedding_chunk_best_effort`)
  - `crates/skill-discovery/src/sqlite_store.rs` (`SqliteCatalogueStore`)
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs` (plus comparison with `v05_retrieval_eval.rs` and `v04_onnx_live_eval.rs`)
  - `docs/release/v0.5/evidence/m0-cold-onnx-baseline.json`
  - `docs/release/v0.5/evidence/m2-cold-onnx-bounded.json`
  - `docs/release/v0.5/evidence/m2-comparison.md`

---

## Executive Summary

The M2 optimizations—dynamic per-batch `seq_len` padding in `OnnxEmbeddingProvider::embed_batch`, `DEFAULT_INDEX_BATCH_SIZE = 16`, and streaming per-chunk `upsert_embeddings_batch`—successfully bound cold ONNX indexing memory on Windows (`224.97 MB` peak RSS vs `1,114.54 MB` in M0, `-79.8%`, under the `512 MB` budget) and improve cold indexing throughput by `5.37x` (`79,412.9 ms` vs `426,758.7 ms`).

No **P0** (crash/data-corruption) blockers were found in the core indexing path, and all 22 non-ignored unit tests across `router-core`, `skill-discovery`, and `skill-ranking` pass. However, the audit identified **2 P1**, **4 P2**, and **4 P3** findings across error observability, long-input handling, SQLite cache invalidation/schema keying, and M0-vs-M2 evidence integrity.

| ID | Severity | Area | Summary |
|---|---|---|---|
| IDX-01 | **P1** | Error Observability & Long Inputs | `search_catalogue` silently swallows `prov.embed_batch` errors (`if let Ok`), dropping all 16 skills in a chunk if any single skill exceeds `MAX_INPUT_BYTES` (16 KB) |
| IDX-02 | **P1** | Evidence Integrity | `m2-comparison.md` reports incorrect M0 single-query latencies (`7.90 ms` / `5.84 ms`) that contradict `m0-cold-onnx-baseline.json` (`132.70 ms` / `123.04 ms`) |
| IDX-03 | **P2** | SQLite Cache Schema | `skill_embeddings` uses `skill_id` as sole `PRIMARY KEY`, causing model switches to overwrite cached vectors instead of keying by `(skill_id, model_id)` |
| IDX-04 | **P2** | Cache Invalidation | `get_embeddings_for_ids` and `search_catalogue` never validate `content_sha256`, serving stale embeddings after skill metadata updates |
| IDX-05 | **P2** | Tokenizer DoS / Long Inputs | `WordPieceTokenizer::encode` has quadratic $O(L^2)$ subword slicing on long unbroken words up to 16 KB |
| IDX-06 | **P2** | Observability & Benchmark Methodology | `store.get_embeddings_for_ids` errors are silently ignored in `search_catalogue`; `measure_peak_rss_mb` on macOS measures current RSS (`ps -o rss=`), not peak RSS |
| IDX-07 | **P3** | SQLite Performance | `upsert_embeddings_batch` uses `tx.execute` instead of `tx.prepare_cached`, and `get_embeddings_for_ids` performs N+1 queries |
| IDX-08 | **P3** | Empty Query Waste | `search_catalogue` loads ONNX and embeds/persists up to 500 candidates even when `query.trim().is_empty()` |
| IDX-09 | **P3** | Code Consistency | `v04_onnx_live_eval.rs` still buffers all embeddings at `MAX_BATCH_SIZE = 64`; `search_catalogue` embeds tags while benchmarks omit tags and write empty `content_sha256` |
| IDX-10 | **P3** | Tokenizer Allocations & Bench Metadata | `WordPieceTokenizer::encode` always allocates/pads to `max_seq_len` (256) before `embed_batch` slices to `seq_len`; `ort_version` is hardcoded in `v05_cold_onnx_baseline.rs` |

---

## Detailed Findings

### [P1] IDX-01: `search_catalogue` silently drops entire 16-skill chunks when `embed_batch` fails (e.g., >16 KB skill text)
- **Location:**
  - `crates/router-core/src/lib.rs:428-457`
  - `crates/skill-ranking/src/embedding_provider.rs:11`, `393-399`, `616-617`
  - `crates/skill-ranking/src/retrieval_backend.rs:105-110`
- **Evidence:**
  - `WordPieceTokenizer::encode` (`embedding_provider.rs:393-399`) returns `Err(EmbeddingError::InputLimitExceeded)` whenever `text.len() > MAX_INPUT_BYTES` (`16 * 1024` bytes).
  - `OnnxEmbeddingProvider::embed_batch` (`embedding_provider.rs:616-617`) propagates `?` on the first failing item, aborting the entire batch.
  - In `SkillRouter::search_catalogue` (`router-core/src/lib.rs:436`), `if let Ok(vecs) = prov.embed_batch(&refs)` has **no `else` branch**:
    - Any error (`InputLimitExceeded`, `InferenceFailed`, `InvalidOutput`, poisoned mutex) is silently ignored.
    - All 16 skills in that `DEFAULT_INDEX_BATCH_SIZE` chunk receive no cached or in-memory embedding, causing `HybridRetrievalBackend::search` (`retrieval_backend.rs:108-110`) to assign `0.0` semantic similarity to all 16 skills.
    - Neither `tracing::warn!`, `cache_warnings`, nor `fallback_reason` records the failure.
  - Note: In `crates/router-core/benches/v05_cold_onnx_baseline.rs:178`, `provider.embed_batch(&refs).expect("embed_batch")` will panic if any skill exceeds `MAX_INPUT_BYTES`.
- **Recommended Fix:**
  - Add an `else` branch on `prov.embed_batch(&refs)` that logs via `tracing::warn!`, appends to `cache_warnings`, and falls back to per-item `prov.embed_one` (or truncates oversized skill text safely before tokenization) so one >16 KB skill does not drop 15 valid neighbors.

---

### [P1] IDX-02: `m2-comparison.md` misstates M0 single-query latencies vs `m0-cold-onnx-baseline.json`
- **Location:**
  - `docs/release/v0.5/evidence/m2-comparison.md:22-23`
  - `docs/release/v0.5/evidence/m0-cold-onnx-baseline.json:19-20`
  - `docs/release/v0.5/evidence/m2-cold-onnx-bounded.json:19-20`
- **Evidence:**
  - `m2-comparison.md:22-23` claims:
    - `Cold Single Query`: M0 Baseline = `7.90 ms`, M2 Bounded = `7.56 ms`, Delta = `-0.34 ms`
    - `Warm Single Query P50`: M0 Baseline = `5.84 ms`, M2 Bounded = `5.74 ms`, Delta = `-0.10 ms`
  - However, `m0-cold-onnx-baseline.json:19-20` records:
    - `"cold_single_query_ms": 132.70399999999998`
    - `"warm_single_query_p50_ms": 123.0355`
  - In M0, `embed_one` padded single queries to fixed `seq_len = 256` (~123–133 ms), whereas M2 dynamic `seq_len` reduced single-query latency to `7.56 ms` / `5.74 ms` (~17.6x / ~21.4x faster). The comparison table in `m2-comparison.md` appears to have copied post-optimization numbers into the M0 column for these two rows.
- **Recommended Fix:**
  - Update `m2-comparison.md:22-23` to match `m0-cold-onnx-baseline.json:19-20` (`132.70 ms` and `123.04 ms`, deltas `-125.14 ms` / `17.55x` faster and `-117.29 ms` / `21.42x` faster).

---

### [P2] IDX-03: `skill_embeddings` primary key is `skill_id` alone, overwriting embeddings across models
- **Location:**
  - `crates/skill-discovery/src/sqlite_store.rs:200-206`, `507-513`, `538-539`
- **Evidence:**
  - `skill_embeddings` defines `skill_id TEXT PRIMARY KEY REFERENCES skills(id) ON DELETE CASCADE` (`sqlite_store.rs:201`), and `upsert_embeddings_batch` uses `ON CONFLICT(skill_id) DO UPDATE SET model_id = excluded.model_id, ...` (`sqlite_store.rs:509-513`).
  - Meanwhile, `get_embeddings_for_ids` filters by `WHERE skill_id = ?1 AND model_id = ?2` (`sqlite_store.rs:539`).
  - If two different `model_id`s are used against the same `skills.db`, each model silently overwrites the other's cached vectors rather than coexisting.
- **Recommended Fix:**
  - Migrate `skill_embeddings` to `PRIMARY KEY (skill_id, model_id)` and `ON CONFLICT(skill_id, model_id) DO UPDATE`.

---

### [P2] IDX-04: `content_sha256` is never checked on read, causing stale cached embeddings
- **Location:**
  - `crates/skill-discovery/src/sqlite_store.rs:529-574`
  - `crates/router-core/src/lib.rs:417-426`, `446`
- **Evidence:**
  - `search_catalogue` (`router-core/src/lib.rs:446`) stores `content_sha256: skill_registry::compute_sha256(txt)`.
  - However, `get_embeddings_for_ids` (`sqlite_store.rs:529-574`) returns all rows matching `(skill_id, model_id)` without comparing `content_sha256`, and `search_catalogue` (`router-core/src/lib.rs:417-426`) only checks `!cached_embeddings.contains_key(&c.id)`.
  - If a skill's `name`, `description`, or `tags` are updated in `skills` via `upsert`/`upsert_batch`, the stale embedding remains in `skill_embeddings` indefinitely.
- **Recommended Fix:**
  - Compare stored `content_sha256` against the current skill text digest in `search_catalogue` (or invalidate `skill_embeddings` inside `upsert_in_tx` when `name`/`description`/`tags` change).

---

### [P2] IDX-05: Quadratic $O(L^2)$ WordPiece subword loop on long unbroken tokens
- **Location:**
  - `crates/skill-ranking/src/embedding_provider.rs:418-445`
- **Evidence:**
  - `WordPieceTokenizer::encode` accepts up to `MAX_INPUT_BYTES` (16,384 bytes) and splits on whitespace. For a single long unbroken token (e.g., a 16 KB base64 string or minified line), `chars.len()` is up to 16,384 and the inner `while start < end` loop performs $O(L^2)$ `String` allocations and `HashMap` lookups before failing to `[UNK]`.
- **Recommended Fix:**
  - Enforce a per-word character cap (e.g., `MAX_WORD_CHARS = 100` or `200`, matching standard BERT WordPiece) and emit `self.unk_id` immediately when exceeded.

---

### [P2] IDX-06: Silent `get_embeddings_for_ids` error swallowing & macOS `peak_rss_mb` methodology gap
- **Location:**
  - `crates/router-core/src/lib.rs:417-421`
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs:90-103`
- **Evidence:**
  - `search_catalogue` (`router-core/src/lib.rs:417`) uses `if let Ok(embs) = store.get_embeddings_for_ids(...)`, silently ignoring SQLite read failures (e.g., corruption or busy timeout), which triggers unnecessary full recomputation and masks DB errors.
  - In `v05_cold_onnx_baseline.rs:90-103`, `measure_peak_rss_mb()` uses `VmHWM` on Linux and `PeakWorkingSet64` on Windows (true high-water marks), but on macOS it runs `ps -o rss= -p <pid>`, which returns **instantaneous** RSS at the end of the phase rather than peak RSS (`ru_maxrss`).
- **Recommended Fix:**
  - Surface `get_embeddings_for_ids` errors in `cache_warnings` + `tracing::warn!` (or propagate corruption errors).
  - On macOS, use `libc::getrusage(RUSAGE_SELF)` (`ru_maxrss` in bytes on Darwin) or `proc_pid_rusage` for true peak RSS measurement.

---

### [P3] IDX-07: SQLite `upsert_embeddings_batch` and `get_embeddings_for_ids` statement/query overhead
- **Location:**
  - `crates/skill-discovery/src/sqlite_store.rs:494-524`, `536-572`
- **Evidence:**
  - `upsert_embeddings_batch` calls `tx.execute(...)` inside the `for emb in embeddings` loop (`sqlite_store.rs:505`) instead of `tx.prepare_cached(...)` (unlike `upsert_in_tx` at line 310).
  - `get_embeddings_for_ids` issues 1 `SELECT` per ID in a loop (`sqlite_store.rs:542-572`: 500 queries in `search_catalogue`, 3,242 queries in `v05_cold_onnx_baseline`).
- **Recommended Fix:**
  - Use `tx.prepare_cached(...)` in `upsert_embeddings_batch` and batch `IN (...)` chunks (e.g., 500 IDs per query) in `get_embeddings_for_ids`.

---

### [P3] IDX-08: `search_catalogue` embeds up to 500 candidates on empty/whitespace queries
- **Location:**
  - `crates/router-core/src/lib.rs:396-459`
  - `crates/skill-discovery/src/sqlite_store.rs:710-712`
  - `crates/skill-ranking/src/retrieval_backend.rs:50-57`
- **Evidence:**
  - When `query` is empty/whitespace, `store.search` returns up to `candidate_limit` (default 200, max 500) via `list_paginated` (`sqlite_store.rs:710-712`). `search_catalogue` then loads ONNX and computes/persists embeddings for all missing candidates, only for `HybridRetrievalBackend::search` (`retrieval_backend.rs:50-57`) to immediately return `ranked: vec![], mode_used: "empty"`.
- **Recommended Fix:**
  - Return early in `search_catalogue` when `query.trim().is_empty()`.

---

### [P3] IDX-09: Benchmark/production parity gaps (`v04_onnx_live_eval.rs`, tag inclusion, `content_sha256`)
- **Location:**
  - `crates/router-core/benches/v04_onnx_live_eval.rs:408-430`
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs:175`, `186`
  - `crates/router-core/benches/v05_retrieval_eval.rs:205`, `218`
  - `crates/router-core/src/lib.rs:432`, `446`
- **Evidence:**
  - `v04_onnx_live_eval.rs:408-430` still uses `MAX_BATCH_SIZE` (64) and buffers all `3,242` `StoredEmbedding` records in memory before calling `upsert_embeddings_batch` once.
  - `search_catalogue` (`router-core/src/lib.rs:432`) embeds `"{name} {description} {tags}"` with `compute_sha256(txt)`, whereas `v05_cold_onnx_baseline.rs` and `v05_retrieval_eval.rs` embed `"{name} {description}"` (no tags) and store `content_sha256: String::new()`.

---

### [P3] IDX-10: Minor pre-padding waste in `WordPieceTokenizer::encode` and hardcoded `ort_version`
- **Location:**
  - `crates/skill-ranking/src/embedding_provider.rs:401`, `461-465`, `629-637`
  - `crates/router-core/benches/v05_cold_onnx_baseline.rs:220`
- **Evidence:**
  - `WordPieceTokenizer::encode` always pads `input_ids`, `attention_mask`, and `token_type_ids` to `self.max_seq_len` (256) before `embed_batch` slices them down to `seq_len`.
  - `v05_cold_onnx_baseline.rs:220` hardcodes `"ort-2.0.0-rc.15 (onnxruntime-1.29.0)"` instead of reading runtime version metadata.

---

## Audit Checklist Coverage

1. **Dynamic sequence padding (`embedding_provider.rs`):** Verified. `seq_len = max_active_len.min(self.manifest.max_seq_len)` (`lines 615-629`) with `.max(1)` guard; mean-pooling over `attention_mask[..seq_len]` (`lines 662-683`) is mathematically equivalent to full-256 padding. Unit parity test `test_dynamic_seq_len_batch_matches_single_embedding` (`lines 986-1030`) exists (marked `#[ignore]` pending `ORT_DYLIB_PATH` + local model).
2. **`DEFAULT_INDEX_BATCH_SIZE = 16`:** Verified across `embedding_provider.rs:10`, `router-core/src/lib.rs:428`, `v05_cold_onnx_baseline.rs:172`, and `v05_retrieval_eval.rs:202`. (`v04_onnx_live_eval.rs:409` still uses `MAX_BATCH_SIZE = 64`).
3. **Streaming SQLite upserts (`sqlite_store.rs`, `router-core/src/lib.rs`):** Verified. Per-16-item `TransactionBehavior::Immediate` commits in `upsert_embeddings_batch` (`sqlite_store.rs:486-527`) with finite-float validation; see IDX-03 and IDX-07 for schema and statement-caching findings.
4. **Memory growth:** Bounded. `search_catalogue` clamps `candidate_limit` to `1..=500` (`lib.rs:396`) and drops chunk buffers per iteration; `v05_cold_onnx_baseline.rs` drops per-chunk vectors each iteration and achieves `224.97 MB` peak RSS (`m2-cold-onnx-bounded.json:28`).
5. **Empty / long inputs:** Empty batch (`&[]`) returns `Ok(vec![])`; `""` encodes to `[CLS, SEP]` (`active_len = 2`); inputs >256 tokens (<=16 KB) truncate cleanly at `max_seq_len - 1`; inputs >16 KB fail with `InputLimitExceeded` (causing IDX-01 in `search_catalogue`); long unbroken words trigger IDX-05; empty queries trigger IDX-08.
6. **Partial indexing failure & cache error observability:** `persist_embedding_chunk_best_effort` (`lib.rs:526-540`) properly logs `tracing::warn!` and appends to `EnterpriseSearchResult::cache_warnings` (verified by unit test at `lib.rs:740-771`). However, `prov.embed_batch` errors (IDX-01) and `store.get_embeddings_for_ids` errors (IDX-06) are silently swallowed.
7. **Interrupted indexing recovery:** Resumable at chunk granularity (`16` skills) because each chunk commits in its own WAL transaction and subsequent runs filter `missing` by `!cached_embeddings.contains_key(&c.id)` (`lib.rs:423-426`). However, `content_sha256` is not validated on read (IDX-04), and `v04_onnx_live_eval.rs` still buffers all embeddings into one final transaction.
8. **M0 vs M2 benchmark methodology & hardware context:** Both `m0-cold-onnx-baseline.json` and `m2-cold-onnx-bounded.json` ran on identical Windows x86_64 16-thread hardware with identical model/vocab SHA-256 and `3,242` skills (`clean-cold-cache`). Peak RSS dropped `79.8%` (`1,114.54 MB` -> `224.97 MB`), cold compute improved `5.37x` (`426.8 s` -> `79.4 s`). See IDX-02 for the `m2-comparison.md` single-query M0 table discrepancy and IDX-06 for macOS RSS measurement.

---

## Verification Executed

- `cargo test --manifest-path C:\Users\worka\.gemini\antigravity\scratch\skills\Cargo.toml -p skill-ranking -p skill-discovery -p router-core --lib`:
  - `router-core`: `6 passed; 0 failed; 0 ignored` (includes `test_best_effort_embedding_persistence_records_diagnostic_warning`)
  - `skill-discovery`: `7 passed; 0 failed; 0 ignored`
  - `skill-ranking`: `9 passed; 0 failed; 0 ignored` (`test_dynamic_seq_len_batch_matches_single_embedding` is `#[ignore]` and not run in default unit test invocation without `--features onnx -- --ignored`)
