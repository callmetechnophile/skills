# Security Review (`1.0.0-rc.1`)

## 1. Static Security Scanning (`skill-security`)
- **Rules Audited & Hardened:** `SEC-EXFIL-001`, `SEC-EXFIL-002`, `SEC-OVERRIDE-001`, `SEC-OVERRIDE-002`, `SEC-DESTRUCT-001`, `SEC-OBFUSC-001`, `SEC-PIPE-001`, `SEC-NET-001`.
- **Expanded Coverage (P0.1):** Added `rm -rf *`, `rm -rf .`, `mkfs.*`, PowerShell `Remove-Item ... -Recurse -Force`, `sh -c "$(curl ...)"`, and `base64 --decode`.
- **Adversarial & False-Positive Corpus:** Added `test_expanded_rules_false_positives_and_documented_evasion_limits` covering all rules, benign CLI docs, and bounded-window evasion limits (`5/5` tests pass).
- **Documented Limitation:** Static pattern scanning is not equivalent to sandboxing or dynamic malware analysis (`SecurityAssessment.disclaimer` and `docs/SECURITY.md`).

## 2. Trust Enforcement & Activation (`skill-activation`, `skill-lifecycle`)
- **Commit SHA Recording:** `SecurityAssessment.commit_sha`, `InstalledSkill.commit_sha`, and `SkillActivationRecord.commit_sha` (`commitSha`) preserve pinned commit identity.
- **Monotonic Escalation & Strict Allowlist:** `worse_trust_status` enforces `Approved < Restricted < Unscanned < Scanning < Quarantined < Rejected`; `commit_verified_ledger_record_unlocked` rejects any trust status other than `APPROVED` or `RESTRICTED`.
- **Supporting-File Scanning:** All non-markdown files in `exact_dir` are validated (no symlinks, no `BLOCKED_BINARY_EXTENSIONS`, valid UTF-8) and scanned with `TrustScanner::scan_with_commit`.

## 3. Filesystem Containment & Windows Path Safety (`skill-lifecycle`)
- **Ancestor Containment:** `validate_ancestor_containment` enforced across install Stage 6/8, uninstall, and `Install` / `Remove` / `RolledBack` WAL recovery (`dest_rel`, `staging_rel`, `backup_rel`).
- **Windows Path Validation:** Rejects `CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`, invalid Windows characters (`<>:"|?*`), and trailing spaces/dots (`is_windows_invalid_segment`).
