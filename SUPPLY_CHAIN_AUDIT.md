# Supply Chain Audit (`1.0.0-rc.1`)

## 1. Policy & CI Controls
- **License & Advisory Policy (`deny.toml`):** Enforces RustSec advisory checks, bans wildcard dependencies and unknown registries/git sources, and allows OSI-approved licenses (`Apache-2.0`, `MIT`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `Unicode-DFS-2016`, `Zlib`, `MPL-2.0`, `CDLA-Permissive-2.0`).
- **CI Supply-Chain Job (`.github/workflows/test.yml`):**
  - `actions/dependency-review-action` on `pull_request`
  - `rustsec/audit-check` (`cargo-audit`)
  - `EmbarkStudios/cargo-deny-action` (`check --locked`)
  - `Secret Pattern Scan` across all tracked source files (including `crates/**/src/*`)
- **Immutable Action Pinning:** Every `uses:` in `test.yml` and `release.yml` is pinned to a 40-character GitHub commit SHA.
- **Lockfile Enforcement:** All Cargo commands in `test.yml` and `release.yml` use `--locked`.

## 2. Local Sandbox Limitation & Exceptions
- `cargo-audit` and `cargo-deny` binaries are not installed in the local Windows sandbox; both are verified in CI via `supply-chain-audit`.
- Optional `onnx` feature uses `ort = "2.0.0-rc.10"` (prerelease), which is why `crates.io` publication remains deferred.
