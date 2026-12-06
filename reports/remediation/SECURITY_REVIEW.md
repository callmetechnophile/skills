# Security Review — `skill-security` & Activation Enforcement

## Scope
- `crates/skill-security/src/lib.rs`
- `crates/skill-activation/src/lib.rs`
- `crates/skill-lifecycle/src/lib.rs` (`record_installation`, `install_skill_impl`)
- `crates/router-core/src/lib.rs` (`SkillRouter::route`)

## Fixes Implemented
1. **Static Scanner Rules (`crates/skill-security/src/lib.rs`):**
   - Fixed `SEC-DESTRUCT-001` fork-bomb regex (`\b:` -> `(?:^|\s):\s*\(\)...`) so standalone `:(){ :|:& };:` is detected.
   - Updated `SEC-EXFIL-001` to detect URL-before-secret exfiltration (`curl -X POST https://... -d @.env`) and eliminated false positives on standard API header auth (`curl -H "X-API-Key: $MY_KEY" https://api.example.com`) and benign `.env.local` setup snippets (`SEC-EXFIL-002`).
   - Expanded `SEC-OBFUSC-001` and `SEC-PIPE-001` for Python (`exec`/`eval`/`base64.b64decode`/`marshal.loads`/`pickle.loads`), JS (`new Function`, `vm.runIn*`), PowerShell (`-e`/`-ec`/`-en`/`-enc`/`-encodedcommand`, `FromBase64String`, `IEX`/`DownloadString`, `iwr|irm | iex`), and shell (`base64 -d | sh`, `curl ... | python3`).
2. **Pinned Commit Identity (`TrustScanner::scan_with_commit`):**
   - Added `scan_with_commit(..., commit_sha: Option<&str>)` so `install_skill_impl` records the resolved immutable commit SHA instead of `"unpinned"`.
3. **Activation & Ledger Trust Enforcement:**
   - `SkillRouter::route` now scans supporting files in local skill directories (`scan_supporting_files_into`) and monotonically merges ledger `security_status` for installed skills so `RESTRICTED` / `QUARANTINED` / `REJECTED` findings in supporting scripts cannot be bypassed.
   - `InstalledTracker::record_installation` enforces an allowlist (`APPROVED` / `RESTRICTED` only, case-normalized), rejecting `UNSCANNED`, `SCANNING`, `REJECTED`, `QUARANTINED`, or unknown statuses.

## Limitations
- `TrustScanner` is a regex-based static pattern scanner; it does not perform AST analysis or dynamic sandboxing, and `scan_supporting_files_into` skips files `> 512 KB` or non-UTF-8 binaries.
