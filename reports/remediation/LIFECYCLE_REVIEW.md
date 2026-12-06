# Lifecycle Review — `skill-lifecycle`

## Scope
- `crates/skill-lifecycle/src/lib.rs` (`validate_relative_dir_path`, `validate_ancestor_containment`, `install_skill_impl`, `uninstall_skill_impl`, `plan_uninstall`, `recover_pending_transactions_unlocked`)

## Fixes Implemented
1. **Install & Recovery Ancestor Containment (`LIFE-01`):**
   - `install_skill_impl` (both pre-lock and inside `with_exclusive_lock`) and `TxOperation::Install` recovery now call `validate_ancestor_containment(&canon_root, &dest_rel_dir)` so symlinked `.agents` or `.agents/skills` ancestors escaping `root_dir` are rejected before creating directories or renaming.
2. **Windows Reserved Names & Dangling Symlinks (`LIFE-02`):**
   - `validate_relative_dir_path` rejects Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, including trailing spaces/dots and extensions) and Windows-illegal characters (`< > : " | ? *`).
   - `install_skill_impl` Stage 1 validates `validate_relative_dir_path(&options.skill)?` before tree/network calls.
   - `validate_ancestor_containment` maps dangling intermediate symlink canonicalization failures to `LifecycleError::InvalidPath`.

## Preserved Guarantees & Limitations
- Preserves PR #13 / PR #16 fixes: `fd-lock` cross-process advisory locking, same-parent `.remove-backup.<tx_id>` staging, `plan_uninstall()` read-only validation for `--dry-run`, and `remove_path_any` / `path_exists_no_follow` symlink safety.
- `sync_parent_dir` remains Unix-only (`#[cfg(unix)]`).
