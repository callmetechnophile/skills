# Cargo Publication Readiness (Agent C)

- **Primary Package:** `skill-router` (`1.0.0-rc.1`), `[lib] skill_router`, `[[bin]] skill-router`
- **Internal Namespace:** `12` `skill-router-*` crates (`0` `publish = false` blockers; all names verified `HTTP 404` available on crates.io)
- **Authentication Support (`scripts/publish-crates.mjs`):**
  - Supports `CARGO_REGISTRY_TOKEN` environment variable **and** standard Cargo credentials (`$CARGO_HOME/credentials.toml` / `~/.cargo/credentials.toml` / `credentials`) without printing tokens.
  - Current local detection: `Cargo auth detected: true (source: cargo-credentials-file)`.
- **Safety & Resume Features:**
  - Strict 13-crate topological order (`leaves -> core -> skill-router`).
  - `cargo package --list` sensitive-file check (blocks `.env`, `.env.*` except `.env.example`, or `credentials`).
  - `cargo publish --workspace --dry-run --locked` across all 13 crates.
  - Durable publication ledger (`target/publish-ledger.json`) + crates.io API version check (`fetchCratesIoVersionState`) to skip already-published matching versions on resume, plus bounded crates.io API propagation polling (`waitForCratesIoPropagation`, 24x5s) between dependent crates.
- **Publication Status:** **NOT PUBLISHED** (no uploads performed during stabilization).
