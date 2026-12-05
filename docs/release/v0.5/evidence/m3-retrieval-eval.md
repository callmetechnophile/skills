# V0.5 M3 — Retrieval Evaluation Report (`real_queries_v3.json`)

## 1. Dataset & Protocol

- **Dataset:** `benchmarks/v0.5/real_queries_v3.json` (`schema_version: 3.0`, `dataset_type: real-repo-skills-provisional-v3`)
- **Dataset SHA-256:** `57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`
- **Corpus:** `3,242` verified on-disk skills (`skills/community` + `skills/core`)
- **Splits:** `60` `tune` (`57` positive, `3` negative) + `36` held-out `eval` (`33` positive, `3` negative) = `96` total queries
- **Review Status:** `provisional-author-curated-blinded-protocol-defined` (see `benchmarks/v0.5/review_protocol.md`; no external human annotators were available during autonomous V0.5 execution)
- **Model:** `sentence-transformers/all-MiniLM-L6-v2` (`1110a243fdf4706b3f48f1d95db1a4f5529b4d41`)
- **Evidence JSON:** `docs/release/v0.5/evidence/m3-retrieval-eval.json`

## 2. Aggregate Metrics with 95% Confidence Intervals (`mean ± 1.96 * std_err`)

### Held-Out `eval` Split (`36` queries: `33` positive, `3` negative)

| Mode | MRR@10 | Recall@10 | nDCG@10 | Zero-Hit (of 33) | P50 (ms) |
|---|---|---|---|---|---|
| `bm25` | `0.464 ± 0.135` | `0.551 ± 0.128` | `0.428 ± 0.106` | `7` | `12.21` |
| `3gram` | `0.510 ± 0.134` | `0.581 ± 0.126` | `0.480 ± 0.110` | `6` | `117.01` |
| `neural_only` | `0.735 ± 0.111` | `0.874 ± 0.073` | `0.742 ± 0.082` | `0` | `21.80` |
| `legacy_hybrid_w035` | `0.522 ± 0.127` | `0.667 ± 0.111` | `0.520 ± 0.100` | `3` | `21.09` |
| `legacy_hybrid_w050` | `0.598 ± 0.128` | `0.697 ± 0.113` | `0.579 ± 0.098` | `3` | `23.05` |
| `rrf_w050` | `0.623 ± 0.121` | `0.747 ± 0.106` | `0.618 ± 0.095` | `2` | `22.77` |
| `rrf_w065` | `0.669 ± 0.124` | `0.747 ± 0.106` | `0.650 ± 0.100` | `2` | `22.94` |
| `calibrated_w050` | `0.599 ± 0.120` | `0.722 ± 0.108` | `0.599 ± 0.095` | `2` | `21.61` |
| `calibrated_w065` | `0.659 ± 0.114` | `0.793 ± 0.095` | `0.661 ± 0.085` | `1` | `22.15` |

### `tune` Split (`60` queries: `57` positive, `3` negative)

| Mode | MRR@10 | Recall@10 | nDCG@10 | Zero-Hit (of 57) | P50 (ms) |
|---|---|---|---|---|---|
| `bm25` | `0.654 ± 0.108` | `0.678 ± 0.097` | `0.583 ± 0.093` | `9` | `12.47` |
| `3gram` | `0.733 ± 0.103` | `0.743 ± 0.090` | `0.663 ± 0.089` | `7` | `117.28` |
| `neural_only` | `0.822 ± 0.082` | `0.871 ± 0.066` | `0.790 ± 0.068` | `2` | `22.71` |
| `calibrated_w065` | `0.788 ± 0.083` | `0.848 ± 0.069` | `0.747 ± 0.074` | `2` | `22.11` |
| `rrf_w065` | `0.785 ± 0.087` | `0.842 ± 0.069` | `0.737 ± 0.075` | `2` | `23.44` |

## 3. Per-Query Failure & Negative-Query Analysis (`calibrated_w065`)

- **Zero-Hit Positive Queries (`3` of `90` positive queries across both splits):**
  - `t02` (`rust/semantic`: `"systems programming lifetimes ownership safe memory"`, expected `rust-pro`, `systems-programming-rust-project`) -> returned `memory-safety-patterns`, `c-pro`, `conversation-memory` (lexical overlap on `"memory"`).
  - `t34` (`ai-ml/semantic`: `"fine tuning open source language models lora"`, expected `finetune-llm`, `finetuning-method-selection`, `unsloth-finetuning`) -> returned `lora-qlora-recipes`, `llm-fine-tuning`, `vision-sft` (valid alternative skills in corpus not yet in the author-curated label set).
  - `e29` (`security/semantic`: `"software supply chain sbom and dependency scanning"`, expected `dependency-scanning`, `sbom-supply-chain`) -> returned `security-scanning-security-dependencies`, `supply-chain-security`, `supply-chain-attack-response` (valid alternative skills in corpus).
- **Negative / Out-of-Domain Queries (`t41`, `t42`, `t60`, `e21`, `e22`, `e36`):**
  - `calibrated_w065` still assigns `top1_score` between `0.7525` and `0.9473` because per-query normalization scales relative to the top candidate pool rather than an absolute similarity cutoff (e.g., `t60` `"medieval stained glass..."` matched `glassmorphism` / `swiftui-liquid-glass` on `"glass"`). Adding an absolute minimum-confidence rejection threshold is recommended for V0.6.
