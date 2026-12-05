# Skill Router V0.5 — Independent Blinded Annotation Instructions (`V0.5-AC-08`)

## 1. Purpose & Independence Requirements

- **Goal:** Independently audit the relevance labels for `benchmarks/v0.5/real_queries_v3.json` (`96` queries: `60` `tune`, `36` held-out `eval`, including `6` out-of-domain negative queries).
- **Minimum Reviewers:** At least **two (2) independent human reviewers** (`Reviewer A` and `Reviewer B`) who did **not** author the provisional labels.
- **Blindness Rules:**
  - Candidate lists in `blinded_candidates.json`, `reviewer_a_template.csv`, and `reviewer_b_template.csv` are deduplicated across retrieval systems (`bm25`, `3gram`, `neural_only`, `rrf_w065`, `calibrated_w065`, etc.) and **shuffled deterministically** (`seed = 20261206`).
  - No retrieval mode names, model scores, ranking positions, or prior author labels are exposed.
  - Reviewers must grade **independently** without discussing labels until after both CSVs are submitted for agreement measurement and adjudication.
  - **Held-out discipline:** `eval` split labels (`36` queries) must never be used to tune retrieval weights or thresholds.

## 2. Graded Relevance Rubric

Assign exactly one integer grade `{0, 1, 2}` to each `(query_id, skill_id)` row in your template CSV:

| Grade | Label | Criteria |
|---|---|---|
| **`2`** | **Highly Relevant** | Primary / authoritative skill directly addressing the query's core domain, technology, and task. |
| **`1`** | **Partially Relevant** | Supporting, adjacent, or closely related skill that is plausibly useful for the query, though not the primary match. |
| **`0`** | **Not Relevant** | Unrelated, wrong domain, or merely shares an accidental keyword without solving the user's task. |

> **Out-of-domain queries:** Some queries intentionally have **no** relevant skills in the `3,242`-skill corpus. Grade every candidate `0` if none are relevant.

## 3. Workflow

1. **Recruitment & Handoff:** Assign `reviewer_a_template.csv` to Reviewer A and `reviewer_b_template.csv` to Reviewer B.
2. **Independent Grading:** Each reviewer fills in the `grade` column (`0`, `1`, or `2`) and optional `notes` column for all rows, saving as `reviewer_a_completed.csv` and `reviewer_b_completed.csv`.
3. **Agreement & Disagreement Report:** Run:
   ```bash
   python benchmarks/v0.5/annotation_package/score_annotations.py \
     --reviewer-a reviewer_a_completed.csv \
     --reviewer-b reviewer_b_completed.csv \
     --out-disagreements disagreements.csv
   ```
   This reports:
   - Raw agreement percentage
   - Unweighted and quadratic-weighted Cohen's kappa ($\kappa$)
   - Krippendorff's alpha ($\alpha$, ordinal and nominal)
   - Per-query disagreement breakdown
4. **Adjudication & Freeze:** Adjudicate every row in `disagreements.csv`, re-run `score_annotations.py --adjudicated adjudicated.csv --out-dataset benchmarks/v0.5/real_queries_v3_human_audited.json` to set `review_status: "human-audited-v3"` and compute the new dataset SHA-256, then re-run `v05_retrieval_eval --enforce-live`.
5. **Sample-Size Limitation:** The held-out `eval` split contains `36` queries (`33` positive, `3` negative). Report 95% confidence intervals alongside point estimates and do not overstate broad generalization from `36` queries.
