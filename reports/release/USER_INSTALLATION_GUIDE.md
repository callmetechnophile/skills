# User Installation Guide — `skill-router` (`1.0.0-rc.1`)

> **Release Status:** Pending final publication of crates `#10–#13` (`skill-router-skill-lifecycle`, `skill-router-execution-engine`, `skill-router-core`, `skill-router`). Do not run `cargo install` from crates.io until publication of `#13` is confirmed complete.

## Single Primary Installation Command

```bash
cargo install skill-router --version 1.0.0-rc.1
```

## Requirements

- **Rust MSRV:** `1.89` or newer
- **Optional Neural Retrieval:** Enable `--features onnx` if using a local ONNX Runtime (`ORT_DYLIB_PATH`) and `all-MiniLM-L6-v2` model; otherwise `skill-router` uses deterministic BM25 fallback automatically.

## Verification After Installation

```bash
skill-router --version
skill-router --help
skill-router doctor --json
```

## Library Usage

Ordinary library consumers only need to depend on `skill-router` (or `skill-router-core` for embedded orchestration):

```rust
use skill_router::SkillRouter;
```
