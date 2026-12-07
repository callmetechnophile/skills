# Final Publication Approval Gate — `skill-router@1.0.0-rc.1`

**Status:** **AWAITING EXPLICIT HUMAN APPROVAL**  
**Repository:** `callmetechnophile/skills` (`main`)  
**Target Version:** `1.0.0-rc.1`  
**Cargo Authentication:** `Cargo auth detected: true (source: cargo-credentials-file)`

## Current Live Registry State

- **Published (`1.0.0-rc.1`):** Crates `#1–#9` (`skill-router-task-intelligence` through `skill-router-agent-orchestrator`) are live on crates.io.
- **Unpublished (`404`):** Only **4 crates** remain to complete the release:
  10. `skill-router-skill-lifecycle@1.0.0-rc.1`
  11. `skill-router-execution-engine@1.0.0-rc.1`
  12. `skill-router-core@1.0.0-rc.1`
  13. `skill-router@1.0.0-rc.1`

## Exact Publication Command

```bash
node scripts/publish-crates.mjs --publish
```

## Post-Publication Plan (Upon Approval)

1. Resume publication of crates `#10–#13` with crates.io propagation polling after each crate (honoring any crates.io rate-limit window if encountered).
2. Verify external consumer installation in a clean directory outside the repo:
   - `cargo install skill-router --version 1.0.0-rc.1`
   - `skill-router --version`, `skill-router --help`, `skill-router doctor --json`
3. Update `README.md` to remove the "pending release approval" qualifier and point directly to `cargo install skill-router --version 1.0.0-rc.1`.
4. Update the existing GitHub pre-release `v1.0.0-rc.1` (`gh release edit v1.0.0-rc.1 --prerelease ...`) preserving tag `v1.0.0-rc.1` and keeping it marked as a pre-release.
5. Write `reports/release/EXTERNAL_CONSUMER_VERIFICATION.md` and update `reports/release/FINAL_RELEASE_REPORT.md`.
