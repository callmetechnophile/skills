# CLI Reliability Report (`1.0.0-rc.1`)

- **All 18 Subcommands Covered (`cli_integration` 12/12 + unit 3/3):** `sort`, `route`, `find`, `inspect`, `sync-catalog`, `index`, `search`, `catalog-stats`, `model-info`, `model-verify`, `model-install`, `install-skill`, `remove-skill`, `list-skills`, `verify-skills`, `recover`, `check-updates`, `doctor`.
- **Error Propagation & Exit Codes:**
  - Invalid CLI usage / empty invocation -> `Cli::command().print_help()`, exit `2`.
  - Operational failures (`verify-skills` drift, missing `--import-json`, `sync-catalog --db` failure, missing mandatory skill) -> exit `1` with actionable error; under `--json`, errors emit structured `{"error": ...}` JSON.
  - Global `--agent`, `--workflow`, and `--no-network` flags propagate cleanly (`SkillRouter::new` wires `.installed-skills.json` + `no_network`).
  - `--neural` and `--no-neural` on `search` enforce mutual exclusion (`conflicts_with`).
- **Offline & Failure Modes:** Missing/corrupt ONNX model or missing `ORT_DYLIB_PATH` falls back deterministically to BM25 (`offline_onnx_integration`, `linux-strict-offline-onnx` CI).
