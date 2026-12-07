# Publication Sequence Audit — `1.0.0-rc.1`

**Script Audited:** `scripts/publish-crates.mjs`  
**Simulation Result (`node scripts/publish-crates.mjs --simulate-publish`):** `PASS` (exit code `0`, without `--allow-dirty`)

## Topological Publication Order (`PUBLISH_ORDER`)

1. `skill-router-task-intelligence@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
2. `skill-router-skill-registry@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
3. `skill-router-runtime-adapters@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
4. `skill-router-issue-analyzer@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
5. `skill-router-skill-discovery@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
6. `skill-router-skill-ranking@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
7. `skill-router-skill-security@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
8. `skill-router-skill-activation@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
9. `skill-router-agent-orchestrator@1.0.0-rc.1` — `PUBLISHED_MATCH` (skip on resume)
10. `skill-router-skill-lifecycle@1.0.0-rc.1` — **NEXT TO PUBLISH** (`cargo publish --locked`)
11. `skill-router-execution-engine@1.0.0-rc.1` — **PENDING** (depends on `#10` propagation)
12. `skill-router-core@1.0.0-rc.1` — **PENDING** (depends on `#10`, `#11` propagation)
13. `skill-router@1.0.0-rc.1` — **FINAL** (depends on `#12` propagation)

## Safety & Resume Guarantees

- **Idempotent Resume:** `scripts/publish-crates.mjs` queries `https://crates.io/api/v1/crates/<name>` before uploading each crate and skips any crate where `1.0.0-rc.1` already exists, recording it in `target/publish-ledger.json`.
- **Propagation Gate:** `waitForCratesIoPropagation` polls crates.io (`24 x 5s`) after each upload before advancing to dependent crates.
- **No `--allow-dirty`:** All tracked files must be clean and committed before running `node scripts/publish-crates.mjs --publish`.
- **Credential Hygiene:** Local authentication detected (`Cargo auth detected: true source: cargo-credentials-file`); no tokens are printed or written to logs.
