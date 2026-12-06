# V0.5-AC-08 Reviewer Invitation Template

> **Status:** Draft template — **not sent**. Replace bracketed placeholders before sending.

**Subject:** Request for Independent Relevance Evaluation — Skill Router V0.5 (`V0.5-AC-08`, ~45–60 min)

Hello [Reviewer Name / Handle],

We are conducting an independent human relevance evaluation (**V0.5-AC-08**) for the open-source **Skill Router** project (`callmetechnophile/skills`) and would appreciate your help as an independent reviewer.

### What You Would Do
- Independently grade **`96` developer queries (`Q001`–`Q096`, `532` candidate `(query, skill)` pairs)** using a simple **`0` / `1` / `2`** relevance rubric (`0 = irrelevant`, `1 = partially relevant`, `2 = strongly relevant`).
- Work **blindly and independently**: no retrieval system names, scores, rankings, partition labels (`tune`/`eval`), or other reviewers' judgments are shown or shared.
- Record your grades in a single CSV template using a **pseudonymous `reviewer_id`** (no private personal information is required in the dataset).

### Package & Time Estimate
- **Package Version:** `v1.3.0` (`benchmarks/v0.5/annotation_package/reviewer/`)
- **Files Provided:** `ANNOTATOR_INSTRUCTIONS.md` + your assigned CSV template (`reviewer_a_template.csv` or `reviewer_b_template.csv`) + `blinded_candidates.json`
- **Estimated Effort:** ~45–60 minutes

### Eligibility & Independence
To preserve blind-review validity, reviewers must:
1. Have technical familiarity with software engineering, CLI/developer tooling, information retrieval, or technical documentation.
2. **Not** be the author of the Skill Router retrieval implementation or provisional labels.
3. **Not** have participated in tuning retrieval parameters or evaluation splits.
4. Agree not to inspect `private/reconciliation_mapping.json` or `benchmarks/v0.5/real_queries_v3.json`, not to share or redistribute the blinded package externally, and not to discuss grades with other reviewers before both submissions are finalized.
5. Note on data retention: only your pseudonymous `reviewer_id`, 1-line technical background, conflict-of-interest confirmation, submission timestamp (UTC), and SHA-256 of your submitted CSV are retained in the public provenance log (no private PII).

If you are willing to participate, please reply with your preferred **pseudonymous `reviewer_id`** and a brief 1-line summary of your relevant technical background + confirmation of no conflict of interest.

Thank you,
[Coordinator Name]
