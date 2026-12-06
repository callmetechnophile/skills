# Performance Results (`1.0.0-rc.1`)

## 1. Enforced Release Benchmark (`RUST-AC-17`, `task-7112`)
Executed `cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench router_benchmarks -- --enforce-thresholds` after final edits:

| Benchmark | Samples | P50 | P95 | P99 | Threshold | Result |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Cold-start initialization** | 100 | `0.061ms` | `0.131ms` | `0.169ms` | `P95 < 20.0ms` | **PASS** |
| **BM25 10k synthetic skills** | 100 | `7.407ms` | `10.728ms` | `14.277ms` | `P95 < 50.0ms` | **PASS** |

## 2. SQLite N+1 Optimization (`P2.4`)
- Eliminated per-record `load_tags_for_skill` N+1 query in `SqliteCatalogueStore::list_paginated` by using an inline ordered `group_concat` subquery (`ORDER BY st.tag ASC`), matching `search()`.

## 3. Existing Corpus & Scale Harnesses
- **3,241 Real Skills:** Verified via `npm run verify:router` (`3241 skills: {"community":3239,"core":2}`) and `v05_retrieval_eval.rs` / `v06_confidence_eval.rs`.
- **100k Synthetic Target:** Covered in `crates/router-core/benches/v04_sqlite_benchmarks.rs` (engineering scale benchmark; not an existing runtime support claim without SQLite pagination).
