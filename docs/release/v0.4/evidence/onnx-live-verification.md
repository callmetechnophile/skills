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
- **Memory & Latency Measurements (workload-specific; not a universal memory requirement):**

| Measurement | Reported Value | Workload / Provenance |
|---|---:|---|
| Baseline RSS | `6.4 MB` | Process before `ModelManager::verify_model` / `OnnxEmbeddingProvider::load` (`onnx-live-verification.json`) |
| RSS after ONNX model load | `165.9 MB` | After loading `model.onnx` + `vocab.txt` + `ort::Session` (`onnx-live-verification.json`) |
| RSS after single-query inference | `165.9 MB` | After cold + 10x warm single-query `embed_one` (`onnx-live-verification.json`) |
| Batch evaluation peak RSS | `782.1 MB` | During `MAX_BATCH_SIZE = 64`, `MAX_SEQ_LEN = 256` synthetic batch evaluation with cached real-repo embeddings (`onnx-live-verification.json`) |
| Cold 3,242-skill embedding + SQLite indexing peak RSS | `1,249.8 MB` | Observed in prior cold-start `v04_onnx_live_eval` run (`c4a976d6`) when embedding all `3,242` real skills from scratch; not a separate field in the latest `onnx-live-verification.json` |
| Model/session initialization | `658.0 ms` | `ModelManager::verify_model` + `OnnxEmbeddingProvider::load` (`onnx-live-verification.json`) |
| Cold single-query inference | `125.3 ms` | First `embed_one` call (`onnx-live-verification.json`) |
| Warm single-query P50 | `120.4 ms` | Median of 10 `embed_one` calls (`onnx-live-verification.json`) |
| Batch throughput | `7.40 texts/s` | `100` synthetic texts in `MAX_BATCH_SIZE = 64` chunks (`onnx-live-verification.json`) |

- **Known Limitation:** Batch embedding at `MAX_BATCH_SIZE = 64`, `MAX_SEQ_LEN = 256` incurs high CPU arena memory (`782.1 MB`–`1,249.8 MB` peak RSS depending on corpus/batch workload). Single-query CLI inference against cached SQLite embeddings uses `165.9 MB` RSS.

## 2. Offline Inference Verification (`crates/router-cli/tests/offline_onnx_integration.rs`)

Executed offline integration tests:

```powershell
$env:ORT_DYLIB_PATH="C:\Users\worka\.gemini\antigravity\scratch\armourIQ-Workflow\.venv\Lib\site-packages\onnxruntime\capi\onnxruntime.dll"
cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration
cargo +stable-x86_64-pc-windows-gnu test -p router-cli --features onnx --test offline_onnx_integration -- --ignored
```

- `test_offline_missing_and_corrupt_model_fallback_is_honest`: Verified missing model dir and corrupted `model.onnx` both fail `model-verify` and fall back honestly (`fallback_used: true`, `mode_used: "lexical-bm25"`).
- `test_live_offline_onnx_inference_and_determinism`: Verified installed `1110a243fdf4706b3f48f1d95db1a4f5529b4d41` model offline (`--no-network`, `HF_HUB_OFFLINE=1`, `TRANSFORMERS_OFFLINE=1`, `NO_PROXY=*`), `fallback_used: false`, `semantic > 0.1`, deterministic `relevanceScore` within `< 1e-5` across two independent subprocesses, and missing `ORT_DYLIB_PATH` fails cleanly without panicking and falls back to `lexical-bm25` (`fallback_used: true`).
- **Windows-local verification:**
  - ONNX inference and determinism were tested on Windows `x86_64` (`--no-network`, `HF_HUB_OFFLINE=1`, `TRANSFORMERS_OFFLINE=1`, `NO_PROXY=*`).
  - Environment-level offline guards were used; this Windows execution did not establish OS-level network isolation.
- **Linux CI verification:**
  - Linux network-isolated offline ONNX integration passed in CI run `47283798727`, job `144876733993` (<https://github.com/callmetechnophile/skills/actions/runs/47283798727/job/144876733993>).
  - The workflow uses `unshare -r -n` when available, with an `ip netns` fallback (`sudo ip netns`).
  - The job checks network unavailability (`curl` to `https://huggingface.co` fails) before executing the offline integration tests.
  - The pinned model (`sentence-transformers/all-MiniLM-L6-v2` @ `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`) and `onnxruntime==1.24.4` are staged and SHA-256 verified before entering the isolated namespace.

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
- **Strategy Conclusion:** On the 3,242-skill real repository corpus (where BM25 suffers from vocabulary mismatch on paraphrase/semantic queries), `neural_only` (`all-MiniLM-L6-v2`) remains the highest-performing strategy (`MRR@10 = 0.735` on `eval`, `0.842` on `tune`). In `EnterpriseSearchOptions::default()`, `use_neural` is `false` and `neural_weight` is `1.0`, so **neural-only is the selected ranking strategy when neural search (`--neural`) is enabled and the ONNX model loads successfully**, with deterministic BM25 fallback when neural inference is unavailable. `HybridCalibrated` and `HybridRrf` remain available only as selectable alternatives (not the default).

## 4. Synthetic Dataset (`benchmarks/v0.4/queries.json`, `corpus_size = 100`, clearly separated from real-repo results)

- `synthetic_eval` (10 queries): `bm25` `MRR@10=1.000 Rec@10=0.920 nDCG@10=0.977` | `neural_only` `MRR@10=1.000 Rec@10=0.960 nDCG@10=0.982` | `calibrated_w065` `MRR@10=1.000 Rec@10=1.000 nDCG@10=0.995`
- `synthetic_tune` (10 queries): `bm25` `MRR@10=1.000 Rec@10=0.600 nDCG@10=0.887` | `neural_only` `MRR@10=1.000 Rec@10=0.760 nDCG@10=0.929` | `calibrated_w065` `MRR@10=1.000 Rec@10=0.740 nDCG@10=0.922`
