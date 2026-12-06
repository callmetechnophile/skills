# Retrieval & Calibration Review — `skill-ranking`

## Scope
- `crates/skill-ranking/src/retrieval_backend.rs`
- `crates/skill-ranking/src/lib.rs`
- `docs/release/v0.6/V0.6_CONFIDENCE_CALIBRATION.md`
- `docs/release/v0.6/evidence/v06-confidence-eval-onnx.json`

## Summary of Behavior & Fixes
1. **Absolute Confidence Calibration & Rank-1 Abstention Policy (PR #18):**
   - `HybridRetrievalBackend::search` computes `abs_lex` (`0.60 * idf_coverage + 0.40 * bm25_sat`) and `abs_sem` (raw cosine similarity) without per-query min-max stretching or provenance/compatibility inflation.
   - Enforces rank-1 abstention (`top_confidence = ranked.first().map(|r| r.confidence_score).unwrap_or(0.0) < 0.42` -> `abstained = true`, `ranked.clear()`) and filters tail candidates `< 0.42` when rank-1 passes.
2. **Edge-Case & Consistency Hardening (`RET-01`):**
   - Added `is_finite()` guards on `neural_weight` and `rrf_k` to prevent `NaN` propagation.
   - Added `limit == 0` explicit abstention.
   - Deduplicated `candidates` by `skill.id` before BM25/ranking so duplicate inputs cannot skew DF/N or emit duplicate results.
   - Preserved fail-closed `0.1` (`LIMITED`) compatibility for `supported_agents: Some(vec![])`, matching `HybridRanker` and `sqlite_store.rs`.

## Separate Evaluation Results (Provisional, `real_queries_v3.json`, `3,241` skills)
- **Real ONNX (`onnx_real`, `all-MiniLM-L6-v2`):** `100%` negative abstention (`0%` FP) and `0.00%` positive false abstention across `neural_only`, `hybrid_calibrated_w035`, and `hybrid_calibrated_w065` on both `tune` (`57/3`) and `eval` (`33/3`).
- **BM25 Fallback (`bm25_fallback`):** `100%` negative abstention (`0%` FP), `8.77%` (`tune`) / `9.09%` (`eval`) positive false abstention, `P50 = 4.00–4.34 ms` (Linux CI).
- **3-Gram Fallback (`ngram_fallback`):** `100%` negative abstention (`0%` FP), `19.30%` (`tune`) / `12.12%` (`eval`) positive false abstention, `P50 = 50.85–50.98 ms` (Linux CI). Recommended opt-in only, not automatic fallback.
- **Mock-Provider Unit Tests:** `27` unit/adversarial tests in `skill-ranking` (`test_v06_1`–`test_v06_17` + existing suite).
