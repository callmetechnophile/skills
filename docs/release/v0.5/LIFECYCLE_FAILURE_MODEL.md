# V0.5 Lifecycle Failure Model

**Status:** Implemented & validated in M1 (`fd-lock` advisory locking + `.skill-router-tx.json` intent recovery).

### Implemented Guarantees & Operating Assumptions
- **Advisory Locking (`fd-lock v4.0.4`):** `<ledger>.lock` is acquired exclusively (`try_write` with bounded `10s` default timeout / `SKILL_ROUTER_LOCK_TIMEOUT_MS`) for `record_installation`, `remove_skill`, `save_ledger`, `recover`, and Stage 8 of `install_skill_impl`; and shared (`try_read`) for `load_ledger`, `list_skills`, and `verify_skills`. Process termination (`kill()`) causes the OS kernel to release the advisory lock automatically.
- **Transaction Intent (`.skill-router-tx.json`):** `Prepared` intent is persisted (via temp file + `sync_all` + rename) before backup/replace, updated to `Committed` after `save_ledger_unlocked`, and removed after backup cleanup. On restart, `recover()` rolls back un-committed `Prepared` transactions (restoring backup) and completes cleanup for `Committed` transactions without blessing unverified content.
- **Platform Assumptions & Limitations:** Advisory locks require processes to use `InstalledTracker` (external editors bypassing `.lock` are outside the coordination boundary). Parent-directory `sync_all` after rename is executed on Unix (`#[cfg(unix)]`); Windows does not support `sync_all()` on directory handles (relies on NTFS metadata flush semantics). Cross-resource atomic transactions across arbitrary filesystem directories and JSON files are not claimed; the guarantee is a serialized, idempotently recoverable protocol.

## Actors

- Process A / Process B: independent CLI processes using the same installation root and ledger path.
- Filesystem: skill directories, staging directories, backup directories, and ledger temporary files.
- Ledger: `.installed-skills.json`.
- Upstream: GitHub content source; upstream operations occur before local commit and are not part of the local consistency boundary.

## Current install/replace sequence

1. Resolve immutable upstream commit and exact directory.
2. Download, validate, scan, and hash content.
3. Run pre-staging `recover()` (acquires and releases its own exclusive lock) and an unlocked pre-staging overwrite/tamper check, then write staged files and verify staged directory hash.
4. Acquire `<ledger>.lock` exclusively (`with_exclusive_lock`), run `recover_pending_transactions_unlocked()`, and re-validate ledger & `dest_abs_dir` state to protect the final mutation.
5. Persist `Prepared` transaction intent to `.skill-router-tx.json` (temp write + `sync_all` + atomic rename).
6. If destination exists, rename destination to backup; rename staging directory to destination; best-effort `sync_parent_dir(&dest_abs_dir)` on Unix.
7. Read ledger, validate expected previous hash, update record, and atomically replace ledger file (`save_ledger_unlocked`), then update `.skill-router-tx.json` to `Committed`. (If `save_ledger_unlocked` fails before publication, attempt rollback and remove `.skill-router-tx.json` **only** if rollback succeeds; otherwise preserve `Prepared` journal and backup. If journal rewrite to `Committed` fails after `save_ledger_unlocked` succeeds and backup cleanup also fails, the original `Prepared` journal remains, and `recover()` still treats it as committed when the ledger's `last_tx_id` and `content_hash` match.)
8. Conditionally remove backup directory/file (`remove_path_any`) and remove `.skill-router-tx.json` **only** if backup cleanup succeeds; otherwise preserve the `Committed` journal for subsequent `recover()` completion.

## Crash-point matrix

| Crash point | Possible on-disk state | Required restart behavior |
|---|---|---|
| Before staging | Existing install and ledger unchanged | No action |
| During staging write | Partial staging directory; old destination intact | Detect and quarantine/remove stale staging safely |
| After staging verified, before backup rename | Complete staging; old destination intact | Revalidate staging or discard it |
| After destination → backup | Backup exists; destination absent; ledger still old | Restore backup unless a durable transaction record proves a later commit |
| After staging → destination, before ledger commit | New destination; ledger still old; backup may exist | Reconcile using hashes and transaction intent; never silently bless unverified content |
| During ledger temp write | Old ledger plus partial temp file | Ignore/quarantine incomplete temp; preserve old ledger |
| After ledger temp fsync, before rename | Old ledger plus complete temp file | Use explicit transaction protocol; do not guess whether temp should commit |
| After ledger rename, before directory fsync | New ledger visible, rename durability after power loss not proven | Durability guarantee must account for parent-directory sync and platform semantics |
| After ledger commit, before backup cleanup | New destination and ledger; stale backup | Verify committed hash, then garbage-collect backup safely |
| During rollback | Destination/backup state may be partial | Recovery must be idempotent and preserve all recoverable copies |

## Concurrency hazards

- Two independent `record_installation` operations can read the same generation and overwrite each other's additions.
- Two independent removals/updates can lose unrelated changes.
- The expected prior content hash check in installation is not protected by a lock spanning read, validation, and write.
- Two installs of the same skill can interleave directory renames and ledger updates.
- Verification can hash a directory while another process replaces it.

## Required protocol properties

1. Lock identity must be stable across processes and based on the canonical ledger/root location.
2. Lock acquisition must be bounded or cancellable; failure must not silently continue without coordination.
3. Every ledger mutation must hold the same lock from read through durable commit.
4. Install/replace must use a durable transaction intent/manifest so restart can distinguish pre-commit and post-commit states.
5. Recovery must be idempotent and preserve the old or new verified directory; ambiguous states must be quarantined, not guessed.
6. Parent-directory durability and atomic rename semantics must be specified separately for Linux, macOS, and Windows.
7. No design may claim a true atomic transaction spanning arbitrary filesystem directory replacement and JSON ledger persistence. The target is a serialized, recoverable protocol with explicit states.

## Fault-injection test plan

- Spawn independent processes that concurrently add different skill records; assert both survive.
- Concurrently update/remove the same skill; assert serialization or deterministic conflict.
- Terminate a child process at every crash point above; restart and assert invariants.
- Re-run recovery multiple times; assert idempotence.
- Hold the lock in one process; assert a second process blocks or returns a bounded lock-timeout error.
- Run verification concurrently with replacement; assert stable snapshot or explicit conflict behavior.
- Repeat on Linux, macOS, and Windows CI.

## Out of scope for this failure model

SQLite catalogue WAL concurrency is a separate subsystem and is not evidence that the JSON lifecycle ledger is cross-process safe.
