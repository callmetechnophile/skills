# Release Artifact Validation (`1.0.0-rc.1`)

- **Workflow Run:** `Release Binaries` `47663412575` (`https://github.com/callmetechnophile/skills/actions/runs/47663412575`) on commit `756ad7bb`.
- **Bundle Artifact:** `release-bundle-with-checksums` (downloaded locally and verified with `Get-FileHash -Algorithm SHA256`, matching `SHA256SUMS.txt` byte-for-byte).

| Artifact | Verified SHA-256 | Contents |
| :--- | :--- | :--- |
| `skill-router-release-v1-launch-ready-aarch64-apple-darwin.tar.gz` | `0147d744baa69fc5546bb6c61c2be42f7f776ee147b04a716cf949cbd16befb5` | `skill-router` (`+x`), `LICENSE`, `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md` |
| `skill-router-release-v1-launch-ready-x86_64-apple-darwin.tar.gz` | `4d234f88a62eea208b454cfc3447123ccf483dabc8bbfdc42431e055c45c9417` | `skill-router` (`+x`), `LICENSE`, `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md` |
| `skill-router-release-v1-launch-ready-x86_64-pc-windows-msvc.zip` | `f10495188396d5470cc011c676bdc7652de8bcee71aad90f8f412ca6a517d016` | `skill-router.exe`, `LICENSE`, `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md` |
| `skill-router-release-v1-launch-ready-x86_64-unknown-linux-gnu.tar.gz` | `b3eb6d575d0876f1178263491e8fd5a25beab960de0e367d935562e615f35de` | `skill-router` (`+x`), `LICENSE`, `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md` |
