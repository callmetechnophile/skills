# V0.5 M2 — Bounded Cold ONNX Indexing Comparison

## 1. Optimization Summary

- **Dynamic per-batch `seq_len` padding** (`crates/skill-ranking/src/embedding_provider.rs`): `OnnxEmbeddingProvider::embed_batch` now pads each batch only to `max_active_len.min(self.manifest.max_seq_len)` instead of always padding every batch to `256` tokens, avoiding oversized ONNX Runtime CPU attention arena allocations on short skill descriptions.
- **Bounded chunked indexing & streaming persistence** (`crates/skill-ranking/src/lib.rs`, `crates/router-core/src/lib.rs`, `crates/router-core/benches/v05_cold_onnx_baseline.rs`): Added `DEFAULT_INDEX_BATCH_SIZE = 16` and streamed `store.upsert_embeddings_batch(...)` per 16-skill chunk instead of accumulating all `3,242` vectors or running `64`-item batches at fixed `seq_len = 256`.

## 2. Before / After Measurement (Identical Hardware, Runtime, Model & Catalogue)

- **Hardware / OS:** AMD Ryzen 7 250 w/ Radeon 780M Graphics (8 cores / 16 logical), 23.31 GB RAM, Windows 11 Pro Insider Preview (Build 29712)
- **Toolchain / Runtime:** `rustc 1.100.0 (0ef1bc386 2026-11-09)` (`+stable-x86_64-pc-windows-gnu`), `ort-2.0.0-rc.15 (onnxruntime-1.29.0)`
- **Model:** `sentence-transformers/all-MiniLM-L6-v2` (`1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, `model_sha256: 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`)
- **Catalogue:** `3,242` real repository skills (`clean-cold-cache`)

| Metric | M0 Baseline (`batch_size=64`, fixed `seq_len=256`) | M2 Bounded (`batch_size=16`, dynamic `seq_len`) | Delta |
|---|---|---|---|
| **Peak RSS (`peak_rss_mb`)** | `1,114.54 MB` | **`173.21 MB`** | **`-941.33 MB` (`-84.5%`)** (Budget: `<= 512 MB`) |
| **Cold Embedding + SQLite Persistence** | `426,758.7 ms` (`426.8 s`) | **`73,829.5 ms` (`73.8 s`)** | **`5.78x` faster** |
| **Batch Throughput** | `7.60 texts/s` | **`43.91 texts/s`** | **`+478%`** |
| **SQLite DB Size** | `10,842,112 bytes` | `9,523,200 bytes` | `-1,318,912 bytes` |
| **RSS After Model Load** | `171.81 MB` | `171.77 MB` | `-0.04 MB` (parity) |
| **Cold Single Query** | `132.70 ms` | `6.73 ms` | `-125.97 ms` (`19.72x` faster) |
| **Warm Single Query P50** | `123.04 ms` | `5.78 ms` | `-117.26 ms` (`21.29x` faster) |

Evidence files:
- M0 Baseline: `docs/release/v0.5/evidence/m0-cold-onnx-baseline.json`
- M2 Bounded: `docs/release/v0.5/evidence/m2-cold-onnx-bounded.json`

## 3. Retrieval Quality & Numerical Parity Verification

- **Unit parity test:** `skill_ranking::embedding_provider::tests::test_dynamic_seq_len_batch_matches_single_embedding` (`--features onnx -- --ignored`) verified `embed_batch(&[short, medium])` matches `embed_one` within `< 1e-5` per dimension (`PASS`).
- **Live retrieval evaluation (`v04_onnx_live_eval --enforce-live` on `benchmarks/v0.4/real_queries.json`, `3,242` skills):**
  - `real-repo:3242:tune` `neural_only`: `MRR@10=0.842`, `Rec@10=0.850`, `nDCG@10=0.792` (`calibrated_w065`: `MRR@10=0.786`, `Rec@10=0.817`, `nDCG@10=0.725`).
  - `real-repo:3242:eval` `neural_only`: `MRR@10=0.735`, `Rec@10=0.817`, `nDCG@10=0.710` (`calibrated_w065`: `MRR@10=0.607`, `Rec@10=0.758`, `nDCG@10=0.607`).
  - Zero retrieval-quality regression vs. V0.4 baseline.
