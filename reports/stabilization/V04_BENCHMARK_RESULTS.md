# V0.4 100k Benchmark Results (Agent C)

- **Branch & Commit:** `main` (`2b66f58330d5d0947631b3b093333758ca70af64`)
- **Environment:**
  - **OS:** Microsoft Windows 11 Pro Insider Preview (`windows` / `x86_64`)
  - **CPU:** AMD Ryzen 7 250 w/ Radeon 780M Graphics (8 cores / 16 threads)
  - **RAM:** `23.31 GB`
  - **Rust Toolchain:** `rustc 1.100.0 (0ef1bc386 2026-11-09)` (`stable-x86_64-pc-windows-gnu`, `bench` optimized profile)
  - **Dataset:** `benchmarks/v0.4/queries.json` (`seed = 42`, `20` queries, `corpus_size = 100,000`)
- **Reproducible Commands:**
  ```powershell
  cargo +stable-x86_64-pc-windows-gnu bench -p skill-router-core --bench v04_retrieval_benchmarks --locked
  cargo +stable-x86_64-pc-windows-gnu bench -p skill-router-core --bench v04_sqlite_benchmarks --locked
  ```
- **Raw Machine-Readable Outputs:**
  - [v0.3-baseline.json](../../benchmarks/v0.4/reports/v0.3-baseline.json)
  - [v0.4-sqlite-fts5.json](../../benchmarks/v0.4/reports/v0.4-sqlite-fts5.json)

## Measured 100,000-Skill Results

| Configuration | MRR@10 | Recall@10 | nDCG@10 | P50 (ms) | P95 (ms) | P99 (ms) | Index / Ingest Time | Throughput (rec/s) | Disk Footprint | Peak RSS (MB) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **In-Memory BM25** (`v0.3-baseline`) | `1.000` | `0.800` | `0.9417` | `67.95` | `94.86` | `96.84` | `168.21 ms` | `243,642.45` | `35,830,389 B` | `346.74` |
| **In-Memory Hybrid (BM25+3-gram)** | `1.000` | `0.760` | `0.9320` | `2554.38` | `2756.81` | `2787.53` | `168.21 ms` | `243,642.45` | `35,830,389 B` | `346.74` |
| **SQLite FTS5 Bounded (`limit=200`)** | `0.800` | `0.480` | `0.7093` | `7.05` | `302.21` | `315.41` | `17,775.35 ms` | `5,625.77` | `81,674,240 B` | `97.84` |
| **Optional ONNX (`--features onnx`)** | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` | `NOT VERIFIED` |

- **Key Observation:** Bounded SQLite FTS5 reduces 100k Peak RSS from `346.74 MB` to `97.84 MB` (`-71.8%`) and P50 latency from `67.95 ms` to `7.05 ms` (`9.6x` faster median), while trading off some recall (`0.480` vs `0.800`) due to the `candidate_limit = 200` FTS5 pre-filter.
