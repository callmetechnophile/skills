# Skill Router V0.5 — Blind Annotation Package (`v1.3.0`)

**Status:** `V0.5-AC-08: NOT VERIFIED — awaiting independent human annotations.`

## Package Layout

- `reviewer/` — **Reviewer-facing blind artifacts (safe to distribute):**
  - `blinded_candidates.json` — `96` blinded queries (`Q001`–`Q096`) and `532` candidate pairs (`split`, `domain`, `tXX`/`eXX` IDs, `shuffle_seed`, mode names, scores, and author labels stripped).
  - `reviewer_a_template.csv` — Independent grading template (`reviewer_id = reviewer_a`).
  - `reviewer_b_template.csv` — Independent grading template (`reviewer_id = reviewer_b`).
  - `single_reviewer_template.csv` — Single-reviewer provisional grading template (`reviewer_id = reviewer_single`).
- `private/` — **Internal reconciliation data (never distribute to reviewers):**
  - `reconciliation_mapping.json` — Maps `Q001`–`Q096` to `original_query_id`, `split`, `domain`, `formulation`, `candidate_count`, `candidate_provenance`, and `ground_truth_relevant`.
- `ANNOTATOR_INSTRUCTIONS.md` — Grading scale, blindness rules, coverage policy, and adjudication procedure.
- `MANIFEST.json` — Reproducibility manifest (package/builder version, `git_commit`, UTC timestamp, `source_dataset_sha256`, `evaluation_evidence_sha256`, `shuffle_seed`, `candidate_coverage_policy`, and SHA-256 of every generated artifact).
- `build_annotation_package.py` — Deterministic package generator.
- `validate_package.py` — Integrity, candidate-count, anti-leakage, and unexpected-file validator.
- `score_annotations.py` — Fail-closed submission validator supporting two-reviewer `V0.5-AC-08` mode (agreement, disagreement export, adjudication-gated `human-audited-v3` export) and single-reviewer provisional mode (`SINGLE_REVIEWER_SUMMARY.json`, `review_status = "single-reviewer-provisional"`, `V0.5-AC-08: NOT VERIFIED`).
- `test_annotation_pipeline.py` — Automated test suite.

## Reproducing & Verifying Integrity

```bash
python benchmarks/v0.5/annotation_package/build_annotation_package.py
python benchmarks/v0.5/annotation_package/validate_package.py
python benchmarks/v0.5/annotation_package/test_annotation_pipeline.py -v
```

## Agreement Statistics & Evaluation Modes

- **Missing Data:** Submissions must be complete (`532/532` pairs). Missing or duplicate rows are rejected fail-closed (`complete_cases_only`).
- **Two-Reviewer `V0.5-AC-08` Mode (`--mode multi`):** Computes raw observed agreement, unweighted Cohen's $\kappa$, **quadratic-weighted Cohen's $\kappa$** (primary ordinal two-reviewer metric, with 500-sample bootstrap 95% CI), nominal Krippendorff's $\alpha$, and **ordinal Krippendorff's $\alpha$**, exports `disagreements.csv`, and gates `human-audited-v3` export on a `VERIFIED` independence record, explicit adjudication, and `synthetic_fixture=False`.
- **Single-Reviewer Provisional Mode (`--mode single --reviewer-single <csv>`):** Computes per-split (`tune`, `eval`, `all`) and per-mode `precision_at_3` / `recall_at_3` / `zero_relevant_top3_queries` over `m3-retrieval-eval.json` `top3_ids`, suppresses $\kappa$/$\alpha$ and adjudication (`inter_rater_agreement_applicable = false`), stamps outputs as `single-reviewer-provisional` (`ac08_status = "NOT VERIFIED"`), and hard-blocks promotion to `human-audited-v3`.
- **Undefined Coefficients:** When expected chance disagreement is `0` (e.g., all ratings fall in one category), $\kappa$ / $\alpha$ is reported explicitly as `null` / `"undefined"` with `undefined_reasons`, never substituted with `0.0` or `1.0`.
