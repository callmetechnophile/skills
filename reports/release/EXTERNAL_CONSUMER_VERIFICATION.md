# External Consumer Verification — `skill-router@1.0.0-rc.1`

**Verification Timestamp:** `2026-12-07T05:27:51Z`  
**Registry Verified:** `https://crates.io/api/v1/crates/<name>` (`HTTP 200`, `1.0.0-rc.1` present for all 13 crates)  
**Toolchain:** `stable-x86_64-pc-windows-gnu`

## Isolated Consumer Install Test

Executed in a clean temporary directory outside the repository (`%TEMP%\skill-router-ext-test-9c6305c0`):

```powershell
cargo install skill-router --version 1.0.0-rc.1 --root $extDir --force
```

- **Install Outcome:** `Installed package skill-router v1.0.0-rc.1 (executable skill-router.exe)` (`release` profile compiled in `3m 25s`, exit code `0`).

## CLI Smoke Checks

| Command | Exit Code | Observed Output |
|---|---|---|
| `skill-router --version` | `0` | `skill-router 1.0.0-rc.1` |
| `skill-router --help` | `0` | Full CLI help listing all subcommands (`sort`, `route`, `find`, `sync-catalog`, `index`, `search`, `catalog-stats`, `model-info`, `model-verify`, `model-install`, `install-skill`, `list-skills`, `verify-skills`, `check-updates`, `inspect`, `remove-skill`, `recover`, `doctor`, `config`, `launch`) |
| `skill-router doctor --json` | `0` | Valid JSON diagnostics (`"onnx_feature_compiled": false`, `"pending_tx_present": false`, `"mandatory_skill_present": false`) |
