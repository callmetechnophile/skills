# Single-Entrypoint Architecture — `skill-router`

**Repository:** `callmetechnophile/skills`  
**Target Version:** `1.0.0-rc.1`

## Architectural Principle

The workspace preserves its 13-crate modular Rust architecture internally while exposing **one primary user-facing product** on crates.io:

- **Primary CLI + Library Entrypoint:** `skill-router` (`crates/router-cli/Cargo.toml`)
- **Single User Installation Command (once crate #13 is published):**
  ```bash
  cargo install skill-router --version 1.0.0-rc.1
  ```

## Layered Dependency Graph

```text
                    crates.io
                        |
                        v
                 skill-router            (#13 - Primary CLI + Public API)
                        |
                        v
                 skill-router-core       (#12 - Orchestration & Policy Core)
                        |
          +-------------+-------------+
          |             |             |
          v             v             v
   skill-discovery  skill-ranking  skill-security
        (#5)            (#6)            (#7)
          |             |             |
          +-------------+-------------+
                        |
          +-------------+-------------+---------------+
          |             |             |               |
          v             v             v               v
   task-intel    skill-registry  runtime-adapters  issue-analyzer
      (#1)            (#2)             (#3)            (#4)
                        |
          +-------------+-------------+---------------+
          |                           |               |
          v                           v               v
  skill-activation         agent-orchestrator   skill-lifecycle -> execution-engine
        (#8)                      (#9)               (#10)              (#11)
```

## Non-Negotiable Constraints Preserved

1. No monolithic crate consolidation: all 13 crates remain cleanly separated by domain responsibility.
2. No renaming or deletion of the 9 already-published `1.0.0-rc.1` crates.
3. End users only need `cargo install skill-router --version 1.0.0-rc.1`; internal crates are resolved automatically via Cargo dependencies.
4. `README.md` currently documents `cargo install skill-router` as pending release approval and will be updated to the live `1.0.0-rc.1` command only after crate #13 propagates to crates.io.
