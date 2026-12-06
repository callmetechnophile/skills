# Installation & Runtime Validation (`1.0.0-rc.1`)

## 1. Release Binary Smoke Verification (Windows GNU)
- `.\target\release\skill-router.exe --version` -> `skill-router 1.0.0-rc.1` (**PASS**)
- `.\target\release\skill-router.exe --agent codex sort "test" --json` -> valid JSON (`"outcome": "test"`, `"class": ["testing"]`) (**PASS**)
- `.\target\release\skill-router.exe index --import-json nonexistent.json` -> exit code `1`, `Error: Import JSON file not found: nonexistent.json` (**PASS**)
- `cli_integration` (`12/12` passed): covers `doctor`, `recover`, `remove-skill --dry-run` / `--yes`, `inspect`, `list-skills`, `verify-skills`, `check-updates`, `sync-catalog`, `install-skill`, `index`, `search`, `catalog-stats`, `model-info`.
- `offline_onnx_integration` (`1` passed, `1` ignored locally): verifies honest BM25 fallback on missing/corrupt model without crashing.

## 2. Cross-Platform Release Matrix (`.github/workflows/release.yml`)
- Targets configured: `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`.
- Native smoke tests (`--version`, `--help`), archive layout checks (`tar -tzf` / `Expand-Archive`), Unix `+x` permission checks, all-4-target presence checks, and `sha256sum -c SHA256SUMS.txt` verification are configured and ready for tag/dispatch execution.
