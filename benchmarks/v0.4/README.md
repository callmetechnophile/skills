# Skill Router V0.4 — Retrieval & Scale Benchmark Suite

## 1. Purpose & Methodology
This benchmark suite establishes a reproducible V0.3 baseline and evaluates V0.4 storage, indexing, and retrieval across **1,000**, **10,000**, and **100,000** skills.

- **Data Provenance:** All 1k/10k/100k corpora in this suite are **deterministic synthetic datasets** generated with a fixed PRNG seed (`42`) and fixed domain templates. They are **not** real-world user query logs. Real repository skills (`catalog/skillsdirectory-index.json` and `skills/`) are evaluated separately.
- **Query & Relevance Dataset:** [`queries.json`](queries.json) contains 20 fixed queries spanning 10 technical domains (10 keyword-aligned queries + 10 paraphrase/multi-concept queries) with graded relevance labels (`2` = primary match, `1` = secondary match, `0` = non-relevant).

## 2. Metrics
- **Retrieval Quality:**
  - `MRR@10` (Mean Reciprocal Rank at cutoff 10)
  - `Recall@10` (Fraction of relevant items `rel > 0` retrieved in top 10)
  - `nDCG@10` (Normalized Discounted Cumulative Gain with graded gains `2^rel - 1` at cutoff 10)
- **Latency & Throughput:**
  - `P50`, `P95`, `P99` query latency (ms)
  - `Index construction duration (ms)`
  - `Catalogue synchronization throughput (records/sec)` (JSON serialization/deserialization + ingestion)
- **Resource Footprint:**
  - `Peak RSS (MB)` (process peak resident set size)
  - `Disk footprint (bytes)` (serialized dataset / database size on disk)

## 3. Reproducibility Instructions
```bash
# Run V0.3 baseline across 1k, 10k, and 100k synthetic skills
cargo bench -p router-core --bench v04_retrieval_benchmarks
```
On Windows GNU toolchain:
```powershell
cargo +stable-x86_64-pc-windows-gnu bench -p router-core --bench v04_retrieval_benchmarks
```
Machine-readable JSON reports are written to `benchmarks/v0.4/reports/v0.3-baseline.json`.
