# Agent Ownership Matrix

| Agent | Role | Scope / Owned Artifacts |
| :--- | :--- | :--- |
| **Agent 0** | Principal Engineer / Coordinator | Architecture, prioritization, `feat/remediation-master` integration, PR creation, final acceptance |
| **Agent 1** | Application Security | `crates/skill-security/`, `crates/skill-activation/`, `SECURITY_REVIEW.md` |
| **Agent 2** | Lifecycle & Filesystem Reliability | `crates/skill-lifecycle/` (containment, Windows paths, WAL recovery, locking) |
| **Agent 3** | Retrieval & Ranking | `crates/skill-ranking/src/lib.rs`, `retrieval_backend.rs` (Unicode, tie-breaking, abstention) |
| **Agent 4** | Embeddings & Model Runtime | `crates/skill-ranking/src/embedding_provider.rs`, `crates/router-core/src/lib.rs` (cache, WordPiece, cosine) |
| **Agent 5** | Catalogue & Database | `crates/skill-discovery/src/sqlite_store.rs` (FTS5, N+1 elimination, tag ordering, cache validation) |
| **Agent 6** | Router & CLI | `crates/router-cli/src/main.rs` (flag propagation, `--json` errors, help output) |
| **Agent 7** | Network & Integrations | `crates/router-core/src/lib.rs`, `crates/skill-discovery/src/lib.rs`, `crates/skill-lifecycle/src/lib.rs` (`--no-network`, rate-limits, timeouts) |
| **Agent 8** | Performance Engineering | `crates/router-core/benches/router_benchmarks.rs`, `PERFORMANCE_RESULTS.md` |
| **Agent 9** | CI/CD & Supply Chain | `.github/workflows/test.yml`, `.github/workflows/release.yml`, `deny.toml`, `SUPPLY_CHAIN_AUDIT.md` |
| **Agent 10** | Documentation & DX | `README.md`, `AGENTS.md`, `ARCHITECTURE.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `.env.example`, `INSTALLATION_AND_RELEASE_GUIDE.md` |
| **Agent 11** | Independent Reviewer (`732f1fc3`) | Read-only independent review of full remediation diff; zero self-approval |
