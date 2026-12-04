# V0.4 Live ONNX Inference & Retrieval Verification Evidence

**Status:** `PASS`  
**Date:** `2026-12-04`  
**Branch:** `feat/v0.4-enterprise-local-models`  
**OS / Arch:** `windows` / `x86_64`  
**Runner Command:**

```powershell
$env:ORT_DYLIB_PATH="C:\Users\worka\.gemini\antigravity\scratch\armourIQ-Workflow\.venv\Lib\site-packages\onnxruntime\capi\onnxruntime.dll"
cargo +stable-x86_64-pc-windows-gnu bench -p router-core --features onnx --bench v04_onnx_live_eval -- --enforce-live
```

## 1. Verified Model Provenance (Matches `onnx-live-verification.json` & `model-manifest.json`)

- **Model ID:** `sentence-transformers/all-MiniLM-L6-v2`
- **Immutable Upstream Revision:** `1110a243fdf4706b3f48f1d95db1a4f5529b4d41` (verified via Hugging Face API `/api/models/sentence-transformers/all-MiniLM-L6-v2/revision/1110a243fdf4706b3f48f1d95db1a4f5529b4d41`)
- **License:** `Apache-2.0`
- **Artifacts:**
  - `model.onnx`: `90,405,214` bytes (`SHA-256: 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`)
  - `vocab.txt`: `231,508` bytes (`SHA-256: 07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3`)
- **Tokenizer & Pooling Configuration:** `wordpiece` (`BertTokenizer`, `do_lower_case: true`), `max_seq_len: 256`, `embedding_dimensions: 384`, `pooling: mean_attention_mask`, `normalize_l2: true`
- **Inference Provider & Runtime:** `CPU` (`16` logical CPUs), `ort-2.0.0-rc.15 (onnxruntime-1.29.0)`
- **Model Verification + Session Init Time:** `658.0 ms`
- **Cold / Warm Single-Query Inference:** `125.3 ms` cold / `120.4 ms` warm P50
- **Batch Embedding Throughput (`MAX_BATCH_SIZE = 64`, `MAX_SEQ_LEN = 256`):** `7.40 texts/sec`
- **Memory Profiling (RSS):** `6.4 MB` baseline → `165.9 MB` after `OnnxEmbeddingProvider::load` → `165.9 MB` after single-query inference → `782.1 MB` peak during `batch_size = 64` evaluation (`1,249.8 MB` during cold `3,242`-skill embedding + SQLite indexing due to ORT CPU arena activations at `[64, 256, 384]`)

## 2. Offline Inference Verification (`crates/router-cli/tests/offline_onnx_integration.rs`)

Executed offline integration tests:

```powershell
$env:ORT_DYLIB_PATH="C:\Users\worka\.gemini\antigravity\scratch\armourIQ-Workflow\.venv\Lib\site-packages\onnxruntime\capi\onnxruntime.dll"
cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration
cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration -- --ignored
```

- `test_offline_missing_and_corrupt_model_fallback_is_honest`: Verified missing model dir and corrupted `model.onnx` both fail `model-verify` and fall back honestly (`fallback_used: true`, `mode_used: "lexical-bm25"`).
- `test_live_offline_onnx_inference_and_determinism`: Verified installed `1110a243fdf4706b3f48f1d95db1a4f5529b4d41` model offline (`--no-network`, `HF_HUB_OFFLINE=1`, `TRANSFORMERS_OFFLINE=1`, `NO_PROXY=*`), `fallback_used: false`, `semantic > 0.1`, deterministic `relevanceScore` within `< 1e-5` across two independent subprocesses, and missing `ORT_DYLIB_PATH` fails cleanly without panicking and falls back to `lexical-bm25` (`fallback_used: true`).
- **Platform Limitation:** Executed on Windows x86_64; Linux `unshare -r -n` network-namespace isolation was not executed on this Windows host. Instead, offline execution is enforced by `--no-network`, zero HTTP client usage in `skill-ranking::embedding_provider` (pure local `std::fs` + `ort` C-API), and `HF_HUB_OFFLINE=1` / `TRANSFORMERS_OFFLINE=1` / `NO_PROXY=*` subprocess guards.

## 3. Expanded Real-Repository Dataset (`benchmarks/v0.4/real_queries.json`)

- **Version / Status:** `2.0` (`real-repo-skills-provisional-v2`, **provisional author-curated** — not multi-annotator human-reviewed)
- **SHA-256:** `b9608d79a763c131f1a6bcc3bea258dcc13cb5606125f62ed2399c0da14e4af7`
- **Size & Splits:** `64` queries across `10` developer domains + negative queries: `42` `tune` (`40` positive + `2` negative), `22` held-out `eval` (`20` positive + `2` negative). All referenced skill IDs validated on disk (`0` missing).

### Real Repository Skills (`corpus_size = 3,242`, `index_construction_ms = 543.6 ms`, `embedding_compute_ms = 457,407.8 ms`, `sqlite_cache_read_ms = 45.1 ms`)

#### Held-Out `eval` Split (`20` positive + `2` negative queries)

| Mode | MRR@10 | Recall@10 | nDCG@10 | P50 (ms) | P95 (ms) | P99 (ms) |
|---|---:|---:|---:|---:|---:|---:|
| `bm25` | 0.339 | 0.433 | 0.305 | 18.44 | 22.84 | 22.98 |
| `3gram` | 0.384 | 0.458 | 0.351 | 137.78 | 165.65 | 165.75 |
| `legacy_hybrid_w035` | 0.410 | 0.600 | 0.418 | 154.27 | 170.58 | 200.96 |
| `legacy_hybrid_w050` | 0.503 | 0.625 | 0.486 | 157.03 | 180.26 | 196.45 |
| `rrf_w050` | 0.557 | 0.683 | 0.543 | 150.73 | 170.59 | 172.04 |
| `rrf_w065` | 0.602 | 0.683 | 0.580 | 157.49 | 180.11 | 205.01 |
| `calibrated_w050` | 0.505 | 0.667 | 0.515 | 151.78 | 162.35 | 168.48 |
| `calibrated_w065` | 0.607 | 0.758 | 0.607 | 153.70 | 162.22 | 162.41 |
| **`neural_only`** | **0.735** | **0.817** | **0.710** | 152.21 | 200.46 | 243.29 |

#### `tune` Split (`40` positive + `2` negative queries)

| Mode | MRR@10 | Recall@10 | nDCG@10 | P50 (ms) | P95 (ms) |
|---|---:|---:|---:|---:|---:|
| `bm25` | 0.638 | 0.625 | 0.537 | 15.84 | 19.87 |
| `3gram` | 0.703 | 0.704 | 0.618 | 142.85 | 191.66 |
| `legacy_hybrid_w035` | 0.719 | 0.708 | 0.636 | 150.58 | 168.33 |
| `legacy_hybrid_w050` | 0.739 | 0.750 | 0.671 | 149.16 | 168.77 |
| `rrf_w050` | 0.716 | 0.750 | 0.660 | 162.23 | 177.83 |
| `rrf_w065` | 0.765 | 0.808 | 0.707 | 158.88 | 173.97 |
| `calibrated_w050` | 0.769 | 0.800 | 0.702 | 144.66 | 158.13 |
| `calibrated_w065` | 0.786 | 0.817 | 0.725 | 147.22 | 172.20 |
| **`neural_only`** | **0.842** | **0.850** | **0.792** | 161.03 | 192.62 |

### Retrieval Fusion Diagnosis
- **Root Cause:** Legacy `HybridLexicalAndNeural` max-normalized BM25 (`norm_bm25` up to `1.0`) while leaving unit-vector cosine similarity uncalibrated in `[0.2, 0.7]`, allowing single-keyword BM25 outliers to override strong semantic matches.
- **Correction:** Added `HybridCalibrated` (min-max cosine calibration) and `HybridRrf` (`k = 60` Reciprocal Rank Fusion) in `HybridRetrievalBackend`, and switched `SkillRouter::search_catalogue` from legacy uncalibrated fusion to `HybridCalibrated`. On `eval`, `calibrated_w065` improved `MRR@10` from `0.410` to `0.607` (`+48%`), `Recall@10` from `0.600` to `0.758`, and `nDCG@10` from `0.418` to `0.607`.
- **Strategy Conclusion:** On the 3,242-skill real repository corpus (where BM25 suffers from vocabulary mismatch on paraphrase/semantic queries), `neural_only` (`all-MiniLM-L6-v2`) remains the highest-performing strategy (`MRR@10 = 0.735` on `eval`, `0.842` on `tune`). Accordingly, `EnterpriseSearchOptions::default()` sets `neural_weight = 1.0` (`neural-only`) when `--neural` is active and valid ONNX inference is available, while `HybridCalibrated` / `HybridRrf` remain available when an explicit weight `< 1.0` or experimental mode is selected, and deterministic BM25 fallback is always preserved.

## 4. Synthetic Dataset (`benchmarks/v0.4/queries.json`, `corpus_size = 100`, clearly separated from real-repo results)

- `synthetic_eval` (10 queries): `bm25` `MRR@10=1.000 Rec@10=0.920 nDCG@10=0.977` | `neural_only` `MRR@10=1.000 Rec@10=0.960 nDCG@10=0.982` | `calibrated_w065` `MRR@10=1.000 Rec@10=1.000 nDCG@10=0.995`
- `synthetic_tune` (10 queries): `bm25` `MRR@10=1.000 Rec@10=0.600 nDCG@10=0.887` | `neural_only` `MRR@10=1.000 Rec@10=0.760 nDCG@10=0.929` | `calibrated_w065` `MRR@10=1.000 Rec@10=0.740 nDCG@10=0.922`
