# Publication Script & Dependency Order Audit (Agent C)

- **Script Audited:** `scripts/publish-crates.mjs`
- **Topological Order Verified:**
  1. `skill-router-task-intelligence@1.0.0-rc.1`
  2. `skill-router-skill-registry@1.0.0-rc.1`
  3. `skill-router-runtime-adapters@1.0.0-rc.1`
  4. `skill-router-issue-analyzer@1.0.0-rc.1`
  5. `skill-router-skill-discovery@1.0.0-rc.1`
  6. `skill-router-skill-ranking@1.0.0-rc.1`
  7. `skill-router-skill-security@1.0.0-rc.1`
  8. `skill-router-skill-activation@1.0.0-rc.1`
  9. `skill-router-agent-orchestrator@1.0.0-rc.1`
  10. `skill-router-skill-lifecycle@1.0.0-rc.1`
  11. `skill-router-execution-engine@1.0.0-rc.1`
  12. `skill-router-core@1.0.0-rc.1`
  13. `skill-router@1.0.0-rc.1`
- **Capabilities Verified:**
  - Supports `CARGO_REGISTRY_TOKEN` and `~/.cargo/credentials.toml` (`Cargo auth detected: true (source: cargo-credentials-file)`).
  - Never prints tokens.
  - Sensitive-file guard rejects `.env` / `credentials` in `cargo package --list`.
  - Runs `cargo publish --workspace --dry-run --locked` cleanly without `--allow-dirty`.
  - Durable resume ledger (`target/publish-ledger.json`) + crates.io API version check (`fetchCratesIoVersionState`) + propagation polling (`24 x 5s`).
