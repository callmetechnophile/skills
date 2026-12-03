# V0.4 Live ONNX Inference Verification Evidence

**Status:** `PASS`  
**Date:** `2026-12-03`  
**Branch:** `feat/v0.4-enterprise-local-models`  
**OS / Arch:** `windows` / `x86_64`  
**Runner Command:**

```powershell
$env:ORT_DYLIB_PATH="C:\Users\worka\.gemini\antigravity\scratch\armourIQ-Workflow\.venv\Lib\site-packages\onnxruntime\capi\onnxruntime.dll"
cargo +stable-x86_64-pc-windows-gnu bench -p router-core --features onnx --bench v04_onnx_live_eval -- --enforce-live
```

## 1. Verified Model Provenance

- **Model ID:** `sentence-transformers/all-MiniLM-L6-v2`
- **Source Revision:** `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`
- **License:** `Apache-2.0`
- **Dimensions:** `384` (L2-normalized unit vectors, attention-mask-aware mean pooling)
- **Max Sequence Length:** `256`
- **`model.onnx`:** `90,405,214` bytes (`SHA-256: 6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452`)
- **`vocab.txt`:** `231,508` bytes (`SHA-256: 07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3`)
- **Model Verification + Session Init Time:** `611.7 ms`
- **Peak Process RSS:** `1250.5 MB`

## 2. Synthetic Dataset Results (`benchmarks/v0.4/queries.json`, `corpus_size = 100`)

Separated `eval` (10 queries) and `tune` (10 queries) splits (`index_construction_ms = 11.6 ms`, `embedding_compute_ms = 13,380.0 ms`, `sqlite_cache_read_ms = 1.3 ms`):

| Split | Mode | MRR@10 | Recall@10 | nDCG@10 | P50 (ms) | P95 (ms) | P99 (ms) |
|---|---|---|---|---|---|---|---|
| `eval` | `bm25` | 1.000 | 0.920 | 0.977 | 0.17 | 0.27 | 0.27 |
| `eval` | `3gram` | 1.000 | 0.920 | 0.975 | 2.23 | 3.02 | 3.02 |
| `eval` | `neural_only` | 1.000 | 0.960 | 0.982 | 120.09 | 140.14 | 140.14 |
| `eval` | `hybrid_w035` | 1.000 | 0.920 | 0.977 | 117.21 | 123.64 | 123.64 |
| `eval` | `hybrid_w050` | 1.000 | 0.920 | 0.977 | 115.56 | 128.70 | 128.70 |
| `tune` | `bm25` | 1.000 | 0.600 | 0.887 | 0.26 | 0.28 | 0.28 |
| `tune` | `3gram` | 1.000 | 0.600 | 0.887 | 2.77 | 4.85 | 4.85 |
| `tune` | `neural_only` | 1.000 | 0.760 | 0.929 | 114.99 | 119.51 | 119.51 |
| `tune` | `hybrid_w035` | 1.000 | 0.600 | 0.887 | 116.24 | 118.58 | 118.58 |
| `tune` | `hybrid_w050` | 1.000 | 0.640 | 0.896 | 117.56 | 125.28 | 125.28 |

## 3. Real Repository Skills Results (`benchmarks/v0.4/real_queries.json`, `corpus_size = 3242`)

Evaluated across all `3,242` real `skills/community/*` and `skills/core/*` entries (`index_construction_ms = 477.8 ms`, `embedding_compute_ms = 424,845.4 ms`, `sqlite_cache_read_ms = 42.7 ms`):

| Mode | MRR@10 | Recall@10 | nDCG@10 | P50 (ms) | P95 (ms) | P99 (ms) |
|---|---|---|---|---|---|---|
| `bm25` | 0.623 | 0.611 | 0.505 | 12.73 | 14.69 | 14.69 |
| `3gram` | 0.640 | 0.736 | 0.560 | 118.80 | 130.97 | 130.97 |
| `neural_only` | **0.833** | **0.847** | **0.771** | 131.51 | 136.25 | 136.25 |
| `hybrid_w035` | 0.646 | 0.806 | 0.602 | 132.29 | 136.10 | 136.10 |
| `hybrid_w050` | 0.683 | 0.806 | 0.639 | 131.13 | 139.34 | 139.34 |

## 4. End-to-End CLI Offline Verification

```powershell
$env:ORT_DYLIB_PATH="C:\Users\worka\.gemini\antigravity\scratch\armourIQ-Workflow\.venv\Lib\site-packages\onnxruntime\capi\onnxruntime.dll"
.\target\release\skill-router.exe search "postgres query optimization" --db .skill-router\live-test.db --neural --no-network --limit 3 --json
```

Observed output:
- `mode_used`: `"hybrid-bm25-neural(sentence-transformers/all-MiniLM-L6-v2)"`
- `fallback_used`: `false`
- Top results: `postgres-best-practices` (`semantic: 0.5498371`), `supabase-postgres-best-practices` (`semantic: 0.49339095`), `postgresql-optimization` (`semantic: 0.61159754`).
