# Repository Profile: SKILLS

## Purpose
SKILLS is a Rust-based skill discovery, ranking, trust-scanning, and lifecycle-management system for AI coding agents and agent runtimes.

## Primary capabilities
- Task triage and bounded work decomposition.
- Lexical and optional neural skill retrieval.
- Skill ranking and confidence handling.
- Static trust and instruction-risk scanning.
- Transactional installation, verification, and recovery.
- Runtime-specific skill activation and execution-plan handoff.

## Ecosystem role
SKILLS supplies reusable capability discovery and safe skill lifecycle management. CUPRUM and other agentic applications may consume it through explicit adapters or stable interfaces.

## Scope boundary
SKILLS discovers and manages capability packages. It is not the agent's reasoning model, general-purpose workflow orchestrator, or engineering simulator.

## Suggested GitHub topics
`rust`, `ai-agents`, `hybrid-search`, `vector-search`, `agent-orchestration`, `security`, `skill-management`

## Status discipline
Distinguish implemented retrieval and lifecycle features from deferred human evaluation, optional interfaces, and experimental neural ranking.
