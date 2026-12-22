# SKILLS — Skill Router
### Rust-Based Capability Discovery, Retrieval, Trust Analysis, and Lifecycle Management

[![Rust](https://img.shields.io/badge/language-Rust-orange)](https://www.rust-lang.org/)
[![Crates.io](https://img.shields.io/crates/v/skill-router)](https://crates.io/crates/skill-router)
[![License](https://img.shields.io/badge/license-Apache--2.0-green)](LICENSE)

**Skill Router** is a native Rust CLI and library for discovering, ranking, inspecting, verifying, and managing capability packages used by AI coding agents and developer runtimes.

It addresses a practical systems problem: large skill catalogues are difficult to search reliably, third-party instructions can be unsafe, and concurrent or interrupted installations can leave local state inconsistent.

**Repository:** [github.com/callmetechnophile/skills](https://github.com/callmetechnophile/skills)  
**Published package:** [skill-router on crates.io](https://crates.io/crates/skill-router)

---

## Engineering objective

Provide a deterministic, offline-capable capability-management layer between an agent runtime and its skill catalogue. The router handles discovery and trust/lifecycle operations; it does not replace the agent's reasoning model or autonomously guarantee that a skill is correct.

## Processing architecture

```mermaid
flowchart TD
    T[Developer task] --> N[Task normalization and triage]
    N --> D[Bounded issue decomposition]
    D --> S[Skill discovery]
    S --> R[Hybrid retrieval and ranking]
    R --> G[Static trust scanning]
    G --> A[Activation planning and hash verification]
    A --> L[Transactional install / lifecycle]
    L --> X[Runtime adapter and execution-plan handoff]
```

## Implemented engineering capabilities

The repository describes a 13-crate Rust workspace and a CLI-first product.

- **Task intelligence:** task normalization, complexity scoring, and bounded work-package decomposition.
- **Catalogue discovery:** local directories, installed-skill metadata, catalogue indexes, GitHub tree sources, and SQLite FTS5.
- **Hybrid retrieval:** BM25 lexical ranking, character 3-gram similarity, optional ONNX embeddings, reciprocal-rank fusion, and calibrated score fusion.
- **Deterministic fallback:** lexical retrieval remains available when optional ONNX support or a verified local model is unavailable.
- **Trust analysis:** static scanning for prompt-injection patterns, exfiltration risks, and destructive command indicators.
- **Integrity verification:** canonical directory hashing with SHA-256.
- **Crash-safe lifecycle:** cross-process advisory locking, transaction metadata, recovery, and rollback-oriented installation management.
- **Runtime handoff:** adapters and execution-plan formatting for supported agent environments.

## Retrieval design

The retrieval stack combines complementary methods rather than depending on a single embedding model:

| Method | Role |
|---|---|
| SQLite FTS5 / BM25 | Fast lexical candidate retrieval |
| Character 3-gram similarity | Robustness to token and naming variation |
| ONNX embeddings (optional) | Local semantic similarity |
| Reciprocal-rank fusion | Combine independent ranked lists |
| Calibrated confidence | Estimate retrieval sufficiency and support abstention |

The optional ONNX path uses a pinned `all-MiniLM-L6-v2` model revision and explicit artifact verification. Models are not silently downloaded. When the optional runtime or model is unavailable, the implementation can fall back to deterministic lexical retrieval.

## Reliability and security engineering

- Advisory locking coordinates concurrent lifecycle operations.
- Transaction metadata supports recovery after interrupted operations.
- Hash verification checks installed directory integrity.
- Static scanning provides a risk signal before activation; it is not a sandbox and cannot prove that arbitrary instructions are safe.
- Retrieval confidence and abstention are intended to prevent weak matches from being presented as reliable results.

## Technology stack

- **Core:** Rust, Cargo workspace
- **Local index:** SQLite FTS5
- **Retrieval:** BM25, 3-gram similarity, optional ONNX Runtime
- **Integrity:** SHA-256
- **Lifecycle:** filesystem operations, advisory locking, transactional recovery
- **Interoperability:** runtime adapters and CLI/JSON interfaces

## Installation

The project publishes the `skill-router` package on crates.io. The README currently documents the `1.0.0-rc.1` release:

```bash
cargo install skill-router --version 1.0.0-rc.1
skill-router --help
```

For optional ONNX support, consult the model installation and verification instructions in the repository. The ONNX shared library and model artifacts must be supplied and verified explicitly.

## Release and evaluation status

The repository identifies `1.0.0-rc.1` as a release candidate. Independent blinded human relevance review (`V0.5-AC-08`) is explicitly deferred/not verified. Single-reviewer provisional evaluation must not be represented as independent human validation.

Use the release-readiness, test-evidence, and security-review documents as the authoritative sources for current qualification status.

## Project boundary

Skill Router manages capability discovery, ranking, trust inspection, activation, and lifecycle. It does not execute arbitrary skill instructions as a security boundary, provide the LLM itself, or replace a full agent orchestrator.

**Engineering focus:** Rust systems programming · information retrieval · hybrid ranking · ONNX inference · local indexing · software supply-chain hygiene · transactional filesystem design
