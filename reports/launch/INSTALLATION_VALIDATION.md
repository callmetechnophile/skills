# Installation Validation (`1.0.0-rc.1`)

- **Downloaded Release Archive Verification (`task-7272`):** Extracted `skill-router-release-v1-launch-ready-x86_64-pc-windows-msvc.zip` from CI run `47663412575` into an isolated directory:
  - Verified contents: `ARCHITECTURE.md`, `CHANGELOG.md`, `LICENSE`, `README.md`, `skill-router.exe`
  - `skill-router.exe --version` -> `skill-router 1.0.0-rc.1` (exit `0`)
  - `skill-router.exe sort "test archive" --json` (outside workspace) -> clean structured JSON error `{"error":"Mandatory sort-the-issue skill is missing from skills/core/sort-the-issue/SKILL.md."}`
- **Workspace Release Binary Verification:**
  - `.\target\release\skill-router.exe --version` -> `skill-router 1.0.0-rc.1`
  - `.\target\release\skill-router.exe --agent codex sort "test" --json` -> valid JSON (`"outcome": "test"`, `"class": ["testing"]`)
  - `.\target\release\skill-router.exe index --import-json nonexistent.json` -> exit `1` (`Error: Import JSON file not found: nonexistent.json`)
- **Cross-Platform CI Smoke Tests (`47663412575`):** `--version` and `--help` executed natively on `ubuntu-latest`, `macos-latest` (`aarch64` & `x86_64`), and `windows-latest`.
