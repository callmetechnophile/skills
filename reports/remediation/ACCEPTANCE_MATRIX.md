# Acceptance Matrix — Gates A–H

| Gate | Requirement | Status | Evidence |
|---|---|---|---|
| **Gate A — Security** | Scanner accuracy, commit identity, supporting-file scan, `TrustPolicy` enforcement | **PASS** | `skill-security` `4/4` (adversarial + false-positive tests), `router-core` supporting-file + monotonic ledger scan, independent review `7ddeac8c`. |
| **Gate B — Lifecycle** | Install/update/uninstall recovery, ancestor containment, Windows paths, symlink safety | **PASS** | `skill-lifecycle` `42/42` + `m0_concurrency_repro` + `m1_durability_tests` `5/5`, independent review `7ddeac8c`. |
| **Gate C — Retrieval** | Deterministic ranking, rank-1 abstention policy, separated ONNX/fallback/mock metrics | **PASS (Provisional)** | `skill-ranking` `27/27`, `v06-confidence-eval-onnx.json` (`100%` neg abstention, `0%` pos FA on ONNX); provisional pending expanded negative-query set. |
| **Gate D — Model & Catalogue** | `model_id@model_revision` cache key, NaN/dim checks, `doc_count`, Unicode FTS5 | **PASS** | `skill-discovery` `8/8`, `router-core` `7/7`, `offline_onnx_integration` (`1` passed / `1` ignored locally; `2/2` in Linux CI). |
| **Gate E — Router & CLI** | `--no-network` enforcement, `SKILL_ROUTER_GITHUB_API_BASE`, JSON stability, dry-run | **PASS** | `cli_integration` `12/12`, `parity-harness.mjs` `7/7`. |
| **Gate F — Performance** | Reproducible benchmarks, P50/P95/P99, RSS measured, scale boundaries honest | **PASS** | `router_benchmarks` (`0.060 ms` cold / `5.748 ms` BM25 10k), `v06-confidence-eval-onnx.json` (`220.96 MB` RSS); `100k` marked untested. |
| **Gate G — CI & Release** | Cross-platform CI, workflow permissions, smoke tests, metadata alignment | **PASS (CI) / NOT READY (Release)** | CI Run `47630549887` (`ubuntu`/`macos`/`windows` + `offline-onnx` + `RUST-AC-17`); `cargo-audit`/`cargo-deny` unavailable locally; `v0.5.0` gated on AC-08. |
| **Gate H — Human Acceptance** | `V0.5-AC-08` >=2 independent human reviewers + adjudication | **BLOCKED / NOT VERIFIED** | PR #17 (`release/v0.5-ac08-qualification`): `0/532` human annotations submitted; `validate_package.py` + `17/17` pipeline tests pass. |
