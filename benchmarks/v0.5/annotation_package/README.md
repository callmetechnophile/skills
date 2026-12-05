# Skill Router V0.5 — Blind Annotation Package (`v1.2.0`)

**Status:** `V0.5-AC-08: NOT VERIFIED — awaiting independent human annotations.`

## Package Layout

- `reviewer/` — **Reviewer-facing blind artifacts (safe to distribute):**
  - `blinded_candidates.json` — `96` blinded queries (`Q001`–`Q096`) and `532` candidate pairs (`split`, `domain`, `tXX`/`eXX` IDs, `shuffle_seed`, mode names, scores, and author labels stripped).
  - `reviewer_a_template.csv` — Independent grading template (`reviewer_id = reviewer_a`).
  - `reviewer_b_template.csv` — Independent grading template (`reviewer_id = reviewer_b`).
- `private/` — **Internal reconciliation data (never distribute to reviewers):**
  - `reconciliation_mapping.json` — Maps `Q001`–`Q096` to `original_query_id`, `split`, `domain`, `formulation`, `candidate_count`, `candidate_provenance`, and `ground_truth_relevant`.
- `ANNOTATOR_INSTRUCTIONS.md` — Grading scale, blindness rules, coverage policy, and adjudication procedure.
- `MANIFEST.json` — Reproducibility manifest (package/builder version, `git_commit`, UTC timestamp, `source_dataset_sha256`, `evaluation_evidence_sha256`, `shuffle_seed`, `candidate_coverage_policy`, and SHA-256 of every generated artifact).
- `build_annotation_package.py` — Deterministic package generator.
- `validate_package.py` — Integrity, candidate-count, anti-leakage, and unexpected-file validator.
- `score_annotations.py` — Fail-closed submission validator, agreement calculator, disagreement exporter, and adjudication-gated dataset exporter.
- `test_annotation_pipeline.py` — Automated test suite (16 test cases).

## Reproducing & Verifying Integrity

```bash
python benchmarks/v0.5/annotation_package/build_annotation_package.py
python benchmarks/v0.5/annotation_package/validate_package.py
python benchmarks/v0.5/annotation_package/test_annotation_pipeline.py -v
```

## Agreement Statistics & Missing-Data Policy

- **Missing Data:** Submissions must be complete (`532/532` pairs). Missing or duplicate rows are rejected fail-closed (`complete_cases_only`).
- **Metrics:** Raw observed agreement, unweighted Cohen's $\kappa$, **quadratic-weighted Cohen's $\kappa$** (primary ordinal two-reviewer metric, with 500-sample bootstrap 95% CI), nominal Krippendorff's $\alpha$, and **ordinal Krippendorff's $\alpha$**.
- **Undefined Coefficients:** When expected chance disagreement is `0` (e.g., all ratings fall in one category), $\kappa$ / $\alpha$ is reported explicitly as `null` / `"undefined"` with `undefined_reasons`, never substituted with `0.0` or `1.0`.
