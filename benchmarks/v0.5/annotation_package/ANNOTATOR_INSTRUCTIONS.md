# Skill Router V0.5 — Independent Blinded Annotation Instructions (`V0.5-AC-08`)

## 1. What You Receive vs. What Remains Private

- **Reviewer-Facing Files (`reviewer/` + this document):**
  - `ANNOTATOR_INSTRUCTIONS.md` (this guide)
  - `reviewer/blinded_candidates.json` (`96` blinded queries `Q001`–`Q096`, `532` candidate pairs)
  - Your assigned CSV template (`reviewer/reviewer_a_template.csv`, `reviewer/reviewer_b_template.csv`, or `reviewer/single_reviewer_template.csv` for provisional single-reviewer evaluation)
- **Private Internal Data (Inaccessible to Reviewers):**
  - `private/reconciliation_mapping.json` (original `tXX`/`eXX` IDs, `tune`/`eval` partition, `domain`, `formulation`, provisional author labels, candidate provenance)
  - `MANIFEST.json` (randomization seed, source SHA-256 hashes)
  - `benchmarks/v0.5/real_queries_v3.json` and `docs/release/v0.5/evidence/m3-retrieval-eval.json`

## 2. Two Evaluation Modes & Independence Rules

- **Two-Reviewer `V0.5-AC-08` Mode (Required for `human-audited-v3`):**
  - At least **two (2) independent reviewers** must grade all `532` pairs without discussing judgments before submission (`reviewer_a_template.csv` and `reviewer_b_template.csv`).
- **Single-Reviewer Provisional Mode (Pre-AC-08 Exploratory Evaluation):**
  - One reviewer may grade all `532` pairs using `reviewer/single_reviewer_template.csv` (`reviewer_id = reviewer_single` or an assigned pseudonym).
  - Single-reviewer results are strictly `single-reviewer-provisional`, suppress inter-rater reliability ($\kappa$/$\alpha$) and adjudication, and **cannot** satisfy `V0.5-AC-08` or be promoted to `human-audited-v3`.
- Each CSV template includes a pseudonymous `reviewer_id` column (`reviewer_a`, `reviewer_b`, `reviewer_single`, or your assigned pseudonym). Do **not** include private personal information.
- Query order and candidate order are randomized; position carries no ranking signal.

## 3. Exact Grading Scale (`0` / `1` / `2`)

Assign one integer grade `{0, 1, 2}` per `(blind_query_id, skill_id)` row:

| Grade | Meaning | Criteria |
|---|---|---|
| **`0`** | **Irrelevant** | Unrelated domain/task, or only shares an accidental keyword without solving the query. |
| **`1`** | **Partially relevant** | Adjacent, supporting, or secondary skill that is plausibly helpful but not the primary match. |
| **`2`** | **Strongly relevant** | Primary / authoritative skill directly addressing the query's core domain and task. |

> Some queries have **no** relevant skills in the corpus; grade every candidate `0` when none apply.

## 4. Candidate Coverage Policy

- Candidate pools are constructed deterministically from `union(provisional_relevant_pool, top3_ids across all 9 retrieval modes in m3-retrieval-eval.json)`, yielding `532` unique `(query, skill)` pairs across `96` queries.
- **Protocol Note:** `benchmarks/v0.5/review_protocol.md` describes a top-10 candidate pool, whereas the recorded V0.5 evaluation artifact (`docs/release/v0.5/evidence/m3-retrieval-eval.json`) stores `top3_ids` per mode. Rather than fabricating candidates outside the recorded evidence, `v1.2.0` uses the exact recorded `top3_ids` unioned with provisional candidates.

## 5. Submission Format & Disagreement-Resolution Procedure

1. Fill in `grade` (`0`, `1`, or `2`) for **every** row (`532` rows; blank or duplicate rows are rejected fail-closed) and optional `notes`.
2. Submit your completed CSV independently to the coordinator.
3. For **two-reviewer `V0.5-AC-08` mode**, the coordinator runs `score_annotations.py --mode multi --reviewer-a ... --reviewer-b ...` to compute raw agreement, unweighted and quadratic-weighted Cohen's $\kappa$ (with 95% bootstrap CI), and nominal and ordinal Krippendorff's $\alpha$, and exports `disagreements.csv`.
   - **Single-reviewer provisional mode:** Run `score_annotations.py --mode single --reviewer-single ...` to produce `SINGLE_REVIEWER_SUMMARY.json` with `review_status = "single-reviewer-provisional"` and `ac08_status = "NOT VERIFIED"`. Inter-rater agreement and disagreement adjudication are not applicable.
4. **Explicit Adjudication Required (`V0.5-AC-08` Mode Only):** Every disagreement row (`grade_a != grade_b`) must be explicitly adjudicated with `adjudicator_id`, `adjudicated_grade` $\in \{0, 1, 2\}$, `rationale`, and `adjudicated_at_utc`. There is **no** automatic fallback to Reviewer A's grade; incomplete adjudication logs fail closed and block dataset export.
