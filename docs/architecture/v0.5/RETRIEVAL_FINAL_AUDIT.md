# V0.5 Retrieval and Evaluation Final Audit

**Auditor:** Agent 2 (`retrieval-auditor`)  
**Branch:** `feat/v0.5-reliability-resource-efficiency`  
**HEAD:** `a5c7dd79d6c508baac4860f823d7d6f41b9d34f0`  
**Scope:** `crates/skill-ranking/`, `crates/router-core/src/lib.rs`, `crates/router-core/benches/v05_retrieval_eval.rs`, `benchmarks/v0.5/real_queries_v3.json`, `benchmarks/v0.5/review_protocol.md`, `docs/release/v0.5/evidence/m3-retrieval-eval.json`, `docs/release/v0.5/evidence/m3-retrieval-eval.md`, and `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md` (`V0.5-AC-08`).

---

## Executive Summary

The V0.5 retrieval evaluation harness, dataset provenance, and metric computations are reproducible and faithfully reported, with **V0.5-AC-08** accurately marked **NOT VERIFIED** (provisional author-curated labels). However, static and empirical auditing of `crates/skill-ranking/` and `m3-retrieval-eval.json` identified **1 P1** and **3 P2** retrieval/scoring issues, **1 P2** evaluation-observation gap (the production `calibrated_w065` mode underperforms `neural_only` across every metric on both `tune` and `eval`), and **3 P3** minor implementation/documentation issues.

| ID | Severity | Area | Summary |
|---|---|---|---|
| **RET-01** | **P1** | Hybrid / Calibrated Scoring | `HybridCalibrated` per-query min-max normalization + `0.33–0.35` non-relevance floor assigns `0.7525–0.9473` `top1_score` to out-of-domain negative queries |
| **RET-02** | **P2** | Retrieval Quality | Production `calibrated_w065` trails `neural_only` on both `tune` (`MRR@10`: `0.788` vs `0.822`) and held-out `eval` (`MRR@10`: `0.659` vs `0.735`, `Recall@10`: `0.793` vs `0.874`) |
| **RET-03** | **P2** | Filtering Order | `bm25_scores`, `max_bm25`, `bm25_ranks`, `sem_ranks`, `min_sem`, and `sem_span` are computed before `REJECTED`/`QUARANTINED` candidates are filtered out |
| **RET-04** | **P2** | Tie-Breaking / Precision | `relevance_score` is rounded to 4 decimals before sorting, creating artificial ties resolved by lexicographical `skill.id` |
| **RET-05** | **P3** | BM25 & Missing Embeddings | `LexicalMatcher::compute_bm25_scores` does not deduplicate repeated query tokens; missing `cached_embeddings` entries silently score `0.0` without telemetry |
| **RET-06** | **P3** | Eval Harness & Reporting | `eval_metrics` divides `Recall@10` by `relevant.len()` instead of `rel > 0` count; `m3-retrieval-eval.md` omits `Precision@1` (`exact_top1_count`) |
| **RET-07** | **P3** | Documentation Typo | `benchmarks/v0.5/review_protocol.md:9` states `4` negative queries while listing `6` IDs (`3` in `tune`, `3` in `eval`) |

---

## 1. BM25, Neural, and Hybrid Retrieval Correctness

### 1.1 BM25 (`LexicalMatcher`)
- **Implementation:** `crates/skill-ranking/src/lib.rs:94-248` (`k1 = 1.5`, `b = 0.75`).
- **Field weighting & IDF:** Scans `name` (weight `3.0`), `tags` (`2.0`), and `description` (`1.0`) (`lib.rs:184-196`), uses Lucene-style non-negative IDF `((1.0 + (n - d + 0.5) / (d + 0.5)).ln()).max(0.0)` (`lib.rs:212-215`), and adds a `+3.0` exact ASCII case-insensitive substring bonus on `skill.name` (`lib.rs:235-237`).
- **Tokenization consistency:** `tokenize` (`lib.rs:106-124`) and `scan_field_tokens` (`lib.rs:126-161`, `TOKEN_BYTE_TABLE` at `lib.rs:251-264`) accept the same ASCII character set (`[a-zA-Z0-9+#.-]`, length `> 1`).
- **Finding [RET-05, P3]:** `compute_bm25_scores` (`lib.rs:164, 225-233`) does not deduplicate `query_tokens`. Repeated words in a query multiply that term's BM25 contribution rather than using query term frequency saturation or unique terms.

### 1.2 Neural Retrieval (`OnnxEmbeddingProvider`)
- **Implementation:** `crates/skill-ranking/src/embedding_provider.rs:349-699`.
- **Tokenization & Pooling:** `WordPieceTokenizer` (`embedding_provider.rs:349-473`) enforces `MAX_INPUT_BYTES = 16384` and `max_seq_len = 256`; `embed_batch` (`embedding_provider.rs:601-698`) dynamically pads each batch to `max_active_len.min(max_seq_len)`, performs mean pooling over `attention_mask` (`embedding_provider.rs:663-680`), and L2-normalizes via `validate_and_normalize_embedding` (`embedding_provider.rs:487-514`).
- **Similarity:** `HybridRetrievalBackend::search` computes `cosine_similarity_unit(&q_vec, doc_vec).max(0.0)` (`crates/skill-ranking/src/retrieval_backend.rs:107`).
- **Finding [RET-05, P3]:** If `cached_embeddings` lacks a candidate's `sk.id` (`retrieval_backend.rs:106-110`), semantic similarity silently defaults to `0.0` without setting `fallback_used` or emitting a warning.

### 1.3 Hybrid Fusion (`HybridRetrievalBackend`)
- **Production wiring:** `crates/router-core/src/lib.rs:480-492` selects `RetrievalMode::HybridCalibrated { neural_weight: opts.neural_weight }` when `use_neural` is enabled and `neural_weight != 1.0`.
- **Finding [RET-01, P1] — Unbounded confidence on out-of-domain queries:**
  In `retrieval_backend.rs:166-179, 216-218`, `HybridCalibrated` computes `min_sem` and `sem_span = (max_s - min_s).max(1e-6)` per query across the candidate pool and maps `cal_sem = ((raw_sem - min_sem) / sem_span).clamp(0.0, 1.0)`. Consequently, the top semantic candidate **always** receives `cal_sem = 1.0` regardless of absolute cosine similarity. Combined with `score = (relevance * 0.65) + (if sk.verified { 0.15 } else { 0.05 }) + (compat * 0.20)` (`retrieval_backend.rs:222-223`), even a zero-relevance verified skill with `supported_agents: None` (`compat = 0.9`) receives a baseline score of `0.33` (`0.35` if explicitly compatible).
- **Finding [RET-02, P2] — `calibrated_w065` underperforms `neural_only`:**
  In `m3-retrieval-eval.json`, `neural_only` outperforms every hybrid mode (`legacy_hybrid_*`, `rrf_*`, `calibrated_*`) on both `tune` and held-out `eval` across all accuracy metrics:
  - **`eval` (`33` positive):** `neural_only` achieves `MRR@10 = 0.735 ± 0.111`, `Recall@10 = 0.874 ± 0.073`, `nDCG@10 = 0.742 ± 0.082`, `Precision@1 = 0.576` (`19/33`), `Zero-Hit = 0`; `calibrated_w065` drops to `0.659 ± 0.114`, `0.793 ± 0.095`, `0.661 ± 0.085`, `0.455` (`15/33`), `Zero-Hit = 1`.
  - **`tune` (`57` positive):** `neural_only` achieves `MRR@10 = 0.822 ± 0.082`, `Recall@10 = 0.871 ± 0.066`, `nDCG@10 = 0.790 ± 0.068`, `Precision@1 = 0.737` (`42/57`), `Zero-Hit = 2`; `calibrated_w065` drops to `0.788 ± 0.083`, `0.848 ± 0.069`, `0.747 ± 0.074`, `0.667` (`38/57`), `Zero-Hit = 2`.
  - Incidental lexical overlap (e.g., `t02` matching `"memory"` -> `memory-safety-patterns`, `c-pro`, `conversation-memory`) pulls irrelevant skills above semantically matched Rust skills.
- **Finding [RET-03, P2] — Security filtering occurs after global normalization and rank computation:**
  `bm25_scores`, `max_bm25` (`retrieval_backend.rs:60-61`), `bm25_ranks`, `sem_ranks` (`138-164`), and `min_sem`/`sem_span` (`166-179`) are all computed **before** `REJECTED`/`QUARANTINED` candidates are skipped (`189-192`). A quarantined/rejected skill with extreme lexical or semantic scores distorts normalization and RRF ranks for all remaining allowed skills.
- **Finding [RET-04, P2] — Pre-sort score rounding:**
  `relevance_score` is rounded to 4 decimal places (`(score * 10000.0).round() / 10000.0` at `retrieval_backend.rs:227`) **before** sorting (`250-255`), which can collapse distinct floating-point scores into lexicographical `skill.id` tie-breaks.

---

## 2. Metric & Confidence-Interval Audit

All aggregate metrics and uncertainty bounds in `docs/release/v0.5/evidence/m3-retrieval-eval.json` were independently recomputed from `per_query` records for `bm25`, `neural_only`, and `calibrated_w065` and verified against `crates/router-core/benches/v05_retrieval_eval.rs:123-182, 346-420`:

- **Formulas verified (`< 1e-12` difference):**
  - `MRR@10`: reciprocal rank of first `rel > 0` hit in top 10 (`0.0` if none).
  - `Recall@10`: `hits_in_top_10 / relevant.len()` (all `relevant` entries in `real_queries_v3.json` have grade `1` or `2`, and max `relevant.len() == 3 <= 10`).
  - `nDCG@10`: `DCG@10 / IDCG@10` with gain `2^rel - 1` (`(1u32 << rel) - 1`) and discount `log2(idx + 2)`.
  - `Precision@1`: `exact_top1_count / positive_query_count`, where `exact_top1_count` counts `(mrr - 1.0).abs() < 1e-9` (`v05_retrieval_eval.rs:356-358`).
  - `Zero-Hit`: count of positive queries with `mrr == 0.0` (`v05_retrieval_eval.rs:353-355`).
  - **95% CI:** `1.96 * sqrt(sample_variance / n)` over positive queries (`n = 57` for `tune`, `n = 33` for `eval`; `v05_retrieval_eval.rs:131-150`). Note that `1.96` is a normal approximation; with `df = 32` on `eval`, `t_{0.975, 32} = 2.037` (~3.9% wider).
- **Finding [RET-06, P3]:**
  1. `v05_retrieval_eval.rs:172` divides `hits` by `relevant.len()` instead of `ideal_rels.len()` (count of `rel > 0`). While harmless on `real_queries_v3.json` (which contains only grades `1` and `2`), any future dataset containing explicit grade-`0` entries in `relevant` would under-report `Recall@10`.
  2. `docs/release/v0.5/evidence/m3-retrieval-eval.md:17-37` omits `Precision@1` (`exact_top1_count`) even though `v05_retrieval_eval.rs:416` computes and serializes it into `m3-retrieval-eval.json`. For completeness, `eval` `Precision@1` is `10/33` (`0.303`) for `bm25`, `19/33` (`0.576`) for `neural_only`, `17/33` (`0.515`) for `rrf_w065`, and `15/33` (`0.455`) for `calibrated_w065`.

---

## 3. Dataset Integrity, Split Separation, and Leakage

- **SHA-256 Verification:** Computed SHA-256 of `benchmarks/v0.5/real_queries_v3.json` = `57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`, matching `benchmarks/v0.5/review_protocol.md:8`, `m3-retrieval-eval.md:6`, `m3-retrieval-eval.json:8`, and `V0.5_ACCEPTANCE_CRITERIA.md:15`.
- **Corpus Integrity:** All `relevant` skill IDs across all `96` queries resolve to existing `SKILL.md` directories among the `3,242` on-disk skills (`skills/core` + `skills/community`).
- **Split Separation & Leakage:**
  - `60` `tune` queries (`57` positive, `3` negative: `t41`, `t42`, `t60`) and `36` `eval` queries (`33` positive, `3` negative: `e21`, `e22`, `e36`).
  - `96/96` unique query IDs and `0` duplicate normalized query texts between `tune` and `eval` (zero query leakage).
  - **Candidate-skill overlap:** `20` of `67` unique relevant skill IDs in `eval` (`29.9%`) also appear as relevant targets in `tune` (e.g., `docker-expert`, `fastapi-pro`, `finetune-llm`, `postgresql`, `rust-pro`, `tdd-workflow`, `terraform-aws`). This is expected in a fixed-corpus benchmark where different query formulations target core skills, but should be noted when interpreting `eval` generalization.
- **Finding [RET-07, P3]:** `benchmarks/v0.5/review_protocol.md:9` states `including 4 negative/no-relevant-skill queries: t41, t42, t60, e21, e22, e36 — 3 in tune, 3 in eval`. The total count is `6`, not `4`.

---

## 4. Negative-Query Per-Query-Normalization Limitation

Across all `6` out-of-domain negative queries (`t41`, `t42`, `t60`, `e21`, `e22`, `e36`), `m3-retrieval-eval.json` confirms the limitation documented in `m3-retrieval-eval.md:45-46`:

| Query ID | Split | `bm25` `top1_score` | `neural_only` `top1_score` | `calibrated_w065` `top1_score` | `calibrated_w065` Top-1 ID |
|---|---|---|---|---|---|
| `t41` | `tune` | `0.9800` | `0.5388` | `0.8993` | `llm-application-dev-prompt-optimize` |
| `t42` | `tune` | `0.9800` | `0.5676` | `0.7525` | `startup-financial-modeling` |
| `t60` | `tune` | `0.9800` | `0.4955` | `0.9473` | `glassmorphism` |
| `e21` | `eval` | `0.9800` | `0.5231` | `0.8979` | `team-calendar` |
| `e22` | `eval` | `0.9800` | `0.5083` | `0.7525` | `hunt-rag-vector` |
| `e36` | `eval` | `0.3300` | `0.4779` | `0.7525` | `varlock` |

- Under `calibrated_w065`, `e22` and `e36` have zero BM25 overlap yet still score `0.7525` (`1.0 * 0.65 * 0.65 + 0.33`) solely because per-query min-max normalization forces the top semantic candidate to `cal_sem = 1.0`.
- Under `bm25`, `e36` has zero token matches across all `3,242` skills and still returns `00-andruia-consultant` (alphabetically first in tie-break) with `top1_score = 0.3300`.
- **Recommendation:** Gate or abstain using an absolute raw cosine similarity threshold (e.g., `raw_metrics.semantic`) and raw BM25 threshold rather than post-normalization `relevance_score`.

---

## 5. `V0.5-AC-08` Provisional Annotation Status

- **Status:** `docs/release/v0.5/V0.5_ACCEPTANCE_CRITERIA.md:17` accurately marks **V0.5-AC-08** as **NOT VERIFIED**.
- **Honest Disclosure:** `benchmarks/v0.5/real_queries_v3.json:3`, `benchmarks/v0.5/review_protocol.md:29-30`, `docs/release/v0.5/evidence/m3-retrieval-eval.json:7`, and `docs/release/v0.5/evidence/m3-retrieval-eval.md:9` all consistently record `review_status: provisional-author-curated-blinded-protocol-defined` and state that no external human annotators participated.
- **Label-Completeness Evidence:** Zero-hit queries `t34` (`"fine tuning open source language models lora"` -> returned `lora-qlora-recipes`, `llm-fine-tuning`, `vision-sft`) and `e29` (`"software supply chain sbom and dependency scanning"` -> returned `security-scanning-security-dependencies`, `supply-chain-security`, `supply-chain-attack-response`) demonstrate that valid corpus skills exist outside the provisional author-curated label sets, reinforcing why external blinded multi-annotator review (`review_protocol.md:31-35`) is required before closing `V0.5-AC-08`.
