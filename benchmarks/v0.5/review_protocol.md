# Skill Router V0.5 — Retrieval Evaluation Dataset & Review Protocol

## 1. Dataset Identity & Provenance

- **File:** `benchmarks/v0.5/real_queries_v3.json`
- **Schema Version:** `3.0`
- **Dataset Type:** `real-repo-skills-provisional-v3`
- **SHA-256:** `57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3`
- **Query Counts:** `96` total queries (`60` `tune` / `36` held-out `eval`, including `6` negative/no-relevant-skill queries: `t41`, `t42`, `t60`, `e21`, `e22`, `e36` — `3` in `tune`, `3` in `eval`)
- **Historical Baseline Preserved:** `benchmarks/v0.4/real_queries.json` (`64` queries: `42` `tune`, `22` `eval`, `SHA-256: b9608d79a763c131f1a6bcc3bea258dcc13cb5606125f62ed2399c0da14e4af7`) remains untouched.

## 2. Graded Relevance Rubric

| Grade | Meaning |
|---|---|
| `2` | Primary / authoritative skill directly addressing the query domain and task |
| `1` | Supporting or closely related skill applicable to the query |
| `0` | Irrelevant skill (or omitted from `relevant` map) |

All skill IDs in `relevant` are validated against the on-disk `skills/community` and `skills/core` directories (`3,242` skills).

## 3. Split Discipline (`tune` vs. `eval`)

- `tune` (`60` queries): Used for inspecting ranking behavior, calibrating fusion weights, and diagnosing failure modes.
- `eval` (`36` queries): Held-out split. Ranking weights and fusion parameters are **never** tuned on `eval`.

## 4. Independent / Blinded Review Workflow & Current Status

- **Current Review Status:** `provisional-author-curated-blinded-protocol-defined`
- **Limitation (Honest Disclosure):** No external human annotators were available during autonomous V0.5 execution. Therefore, `real_queries_v3.json` is author-curated and **must not** be represented as independently human-audited.
- **Blinded Review Protocol for External Auditors:**
  1. Export queries and top-10 candidate skill IDs/descriptions from multiple retrieval modes (`bm25`, `neural_only`, `calibrated_w065`, `rrf_w065`) with mode labels stripped and candidate order randomized.
  2. Have >= 2 independent reviewers assign `{0, 1, 2}` relevance grades per `(query, skill_id)` pair using Section 2's rubric without seeing existing labels.
  3. Compute inter-annotator agreement (Cohen's kappa / Krippendorff's alpha) and adjudicate disagreements.
  4. Once adjudicated, update `review_status` to `human-audited-v3` and record the new SHA-256.
