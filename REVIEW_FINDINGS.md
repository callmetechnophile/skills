# Independent Review Findings (`Agent 11` — Conversation `732f1fc3`)

All findings reported by Agent 11 (`732f1fc3`) against the P0/P1/P2 remediation diff were resolved and re-verified with the full workspace validation suite (`task-7112`, exit `0`).

| # | Severity | Finding | Location | Resolution |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **HIGH** | `test_expanded_rules_false_positives_and_documented_evasion_limits` asserted `"Static pattern scanning"` instead of `"Static security scanning"`. | `crates/skill-security/src/lib.rs:484` | **RESOLVED** — Updated assertion to `"Static security scanning"`; `skill-security` 5/5 pass. |
| **2** | **HIGH** | `SkillRouter::new` passed `.agents/skills-ledger.json` instead of `.installed-skills.json` to `InstalledTracker::with_config`, causing split-brain ledger state. | `crates/router-core/src/lib.rs:113` | **RESOLVED** — Updated to `root.join(".installed-skills.json")` matching `InstalledTracker::new`, `InstalledRegistry::new`, and `router-cli`. |
| **3** | **MEDIUM** | `Secret Pattern Scan` in CI excluded `:!crates/**/src/*`, skipping production Rust source files. | `.github/workflows/test.yml` | **RESOLVED** — Removed `:!crates/**/src/*` exclusion so all production Rust sources are scanned. |
| **4** | **LOW** | Inline `group_concat(st.tag, char(31))` in `search` and `list_paginated` lacked `ORDER BY`, unlike `load_tags_for_skill`. | `crates/skill-discovery/src/sqlite_store.rs:771,847` | **RESOLVED** — Wrapped in ordered subquery `(SELECT st.tag AS tag FROM skill_tags st WHERE st.skill_id = s.id ORDER BY st.tag ASC)`. |
| **5** | **LOW** | `INSTALLATION_AND_RELEASE_GUIDE.md` omitted `SKILL_ROUTER_GITHUB_RAW_BASE` and `SKILL_ROUTER_REGISTRY_URL`. | `docs/release/v0.5/INSTALLATION_AND_RELEASE_GUIDE.md:110` | **RESOLVED** — Added both env vars, `GITHUB_TOKEN`, `NO_COLOR`, and CLI binary rollback instructions. |
| **6** | **INFO** | `SkillActivationRecord` added `commit_sha: Option<String>` (`commitSha`). | `crates/skill-activation/src/lib.rs:55` | Wire JSON remains backwards-compatible (`skip_serializing_if = "Option::is_none"`). |
