# Supply Chain Audit (`1.0.0-rc.1`)

- **Immutable Action Pinning:** Every `uses:` in `.github/workflows/test.yml` and `.github/workflows/release.yml` is pinned to a 40-character GitHub commit SHA (`actions/checkout`, `dtolnay/rust-toolchain`, `actions/setup-node`, `actions/upload-artifact`, `actions/download-artifact`, `softprops/action-gh-release`, `actions/dependency-review-action`, `EmbarkStudios/cargo-deny-action`).
- **Lockfile & Feature Enforcement:** All Cargo commands in CI and release workflows pass `--locked`; `clippy` passes `--all-features -- -D warnings`.
- **Policy (`deny.toml`):** Allows OSI-approved licenses (`Apache-2.0`, `MIT`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `Unicode-DFS-2016`, `Zlib`, `MPL-2.0`, `CDLA-Permissive-2.0`), denies wildcard deps and unknown registries/git sources.
- **Accepted Informational Exceptions:** `RUSTSEC-2026-0543` (`chrono`, unmaintained) and `RUSTSEC-2024-0449` (`unsafe-libyaml` via `serde_yaml 0.9`, unmaintained) — zero security CVEs; migration deferred post-V1.
- **Prerelease `ort` Implication:** `skill-ranking` carries optional `ort = "2.0.0-rc.10"` (`--features onnx`); 7 internal workspace crates use `publish = false`, so `crates.io` publication remains deferred and V1 distributes via GitHub Releases and `cargo install --git`.
