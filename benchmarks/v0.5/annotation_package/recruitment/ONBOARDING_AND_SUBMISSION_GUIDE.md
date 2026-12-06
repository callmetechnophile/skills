# V0.5-AC-08 Reviewer Onboarding, Submission & Validation Guide

## 1. Onboarding (Coordinator Steps)
1. Verify eligibility and record pseudonymous `reviewer_id` in `ELIGIBILITY_AND_CONFLICT_CHECKLIST.md`.
2. Send **only**:
   - `benchmarks/v0.5/annotation_package/ANNOTATOR_INSTRUCTIONS.md`
   - `benchmarks/v0.5/annotation_package/reviewer/blinded_candidates.json`
   - Assigned CSV template (`reviewer_a_template.csv` **or** `reviewer_b_template.csv`, never both to the same person).
3. **Never** send `private/reconciliation_mapping.json` or `benchmarks/v0.5/real_queries_v3.json`.

## 2. Annotation Submission Procedure (Reviewer Steps)
1. Fill in `grade` (`0`, `1`, or `2`) for every row (`532` rows across `Q001`–`Q096`) and optional `notes`.
2. Verify `reviewer_id` is set to your assigned pseudonym.
3. Submit the completed CSV (`<reviewer_id>_completed.csv`) directly to the coordinator (do not post publicly before both reviewers submit).

## 3. Submission Validation Checklist (Coordinator Steps)
Upon receiving each completed CSV:
- [ ] Record exact **submission timestamp (UTC)**, **package version (`1.3.0`)**, and **file SHA-256** in `REVIEWER_TRACKER.md`.
- [ ] Confirm row count equals `532` (`96` queries `Q001`–`Q096`).
- [ ] Confirm zero blank/missing `grade` values and all `grade` entries $\in \{0, 1, 2\}$.
- [ ] Confirm `blind_query_id` and `skill_id` columns match `reviewer/*_template.csv` exactly.
- [ ] Confirm `reviewer_id` is pseudonymous (no private PII) and differs between Reviewer A and Reviewer B.
- [ ] Only after **both** independent submissions pass validation, run `score_annotations.py --mode multi` to compute agreement (`raw`, Cohen's $\kappa$, Krippendorff's $\alpha$) and generate `disagreements.csv` for adjudication.

## 4. Disagreement Adjudication Procedure
1. Every row where `grade_a != grade_b` in `disagreements.csv` must be explicitly adjudicated (no automatic fallback to Reviewer A).
2. The adjudicator records `adjudicator_id`, `adjudicated_grade` $\in \{0, 1, 2\}$, `rationale`, and `adjudicated_at_utc` (`YYYY-MM-DDTHH:MM:SSZ`) for every disagreement.
3. Re-run `score_annotations.py --mode multi` with `--adjudicated <disagreements_adjudicated.csv>` and `--out-dataset <human_audited_v3.json>` only after `reviewer_independence_record.json` is `VERIFIED`.

## 5. Data Retention & Provenance Requirements
- Store only pseudonymous `reviewer_id` and `adjudicator_id` values in repository artifacts (never store private PII, emails, or real names in CSVs or JSONs).
- Retain raw submitted CSVs, `reviewer_independence_record.json`, `disagreements.csv`, `AGREEMENT_SUMMARY.json`, and exact SHA-256 hashes alongside `MANIFEST.json` (`source_dataset_sha256`: `57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`) for auditability.
