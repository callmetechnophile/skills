# Blockers & Deferred External Dependencies

| Item | Classification | Reason / Completion Criterion |
| :--- | :--- | :--- |
| **V0.5-AC-08 Independent Human Review** | **DEFERRED** | External blinded human reviewer #2 annotation has not been performed. Preserved untouched on draft `PR #17`. Must not be fabricated or simulated. Completion criterion: independent reviewer submits blinded annotations and `adjudicate_annotations.py` passes thresholds. |
| **`crates.io` Registry Publish** | **DEFERRED** | 7 internal crates carry `publish = false`, and `skill-ranking` carries optional prerelease `ort = "2.0.0-rc.10"`. Distribution for V1 is via GitHub Releases and `cargo install --git` / `--path`. |
| **Local `cargo-audit` & `cargo-deny` Execution** | **BLOCKED LOCALLY / CI-ENFORCED** | `cargo-audit` and `cargo-deny` binaries are not installed in the local Windows sandbox; both are enforced in `.github/workflows/test.yml` (`supply-chain-audit` job) with `deny.toml`. |
| **Live Offline ONNX Integration Test** | **IGNORED LOCALLY / CI-ENFORCED** | `test_live_offline_onnx_inference_and_determinism` is `#[ignore]` without a staged `all-MiniLM-L6-v2` model and `ORT_DYLIB_PATH`; executed in CI under `linux-strict-offline-onnx`. |
| **Cross-Platform Release Matrix (`macos`, `linux`, `windows-msvc`)** | **CI-ENFORCED** | Local verification ran on Windows GNU; `.github/workflows/release.yml` executes native builds and smoke tests on `ubuntu-latest`, `macos-latest`, and `windows-latest` on tag/dispatch. |
