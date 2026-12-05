# V0.5-AC-08 Reviewer Eligibility & Conflict-of-Interest Checklist

Each prospective reviewer must satisfy **all** criteria before receiving `reviewer/` materials:

## 1. Technical Qualification (At Least One Required)
- [ ] Software engineering / systems development experience
- [ ] Information retrieval or search-relevance evaluation experience
- [ ] Technical documentation or developer-tooling curation experience

## 2. Independence & Blindness Requirements (All Required)
- [ ] **Not** the author of `crates/skill-ranking/` or `crates/router-core/` retrieval code
- [ ] **Not** the author of `benchmarks/v0.5/real_queries_v3.json` provisional labels
- [ ] Did **not** participate in tuning retrieval weights (`calibrated_w065`, `rrf_w065`, etc.) or evaluation splits
- [ ] Agrees to grade all `532` candidate pairs independently without consulting other reviewers or external ground-truth files
- [ ] Agrees to use a pseudonymous `reviewer_id` (no private PII in submitted CSVs)

## 3. Conflict-of-Interest Disclosure Record

| Pseudonymous `reviewer_id` | Relevant Background (1-line) | Conflict of Interest Declared? | Eligibility Verified By | Date (UTC) |
|---|---|---|---|---|
| `reviewer_a` *(unassigned)* | — | — | — | — |
| `reviewer_b` *(unassigned)* | — | — | — | — |
