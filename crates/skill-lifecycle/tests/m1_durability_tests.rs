use skill_lifecycle::{InstalledSkill, InstalledTracker, LifecycleError};
use skill_registry::compute_directory_sha256;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn dummy_skill(id: &str, hash: &str) -> InstalledSkill {
    InstalledSkill {
        skill_id: id.to_string(),
        name: id.to_string(),
        version: "1.0.0".to_string(),
        source: format!("acme/{}", id),
        commit_sha: "a".repeat(40),
        license: "MIT".to_string(),
        installation_path: format!(".agents/skills/{}", id),
        target_agent: "antigravity".to_string(),
        content_hash: hash.to_string(),
        trust_status: "APPROVED".to_string(),
        installed_at: chrono::Utc::now(),
        last_verification: chrono::Utc::now(),
    }
}

fn wait_for_file(path: &Path, timeout: Duration) {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > timeout {
            panic!("Timed out waiting for {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn test_m1_concurrent_add_and_remove_across_processes() {
    if let Ok(mode) = std::env::var("SR_M1_MIXED_WORKER") {
        let root = std::env::var("SR_M1_ROOT").unwrap();
        let tracker = InstalledTracker::new(&root);
        match mode.as_str() {
            "ADD_A" => {
                tracker
                    .record_installation(dummy_skill("skill-a", "hash-a"), false)
                    .unwrap();
            }
            "ADD_B" => {
                tracker
                    .record_installation(dummy_skill("skill-b", "hash-b"), false)
                    .unwrap();
            }
            "REMOVE_SEED" => {
                tracker.remove_skill("skill-seed").unwrap();
            }
            _ => panic!("unknown worker"),
        }
        return;
    }

    let root = std::env::temp_dir().join(format!("sr_m1_mixed_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let tracker = InstalledTracker::new(&root);
    tracker
        .record_installation(dummy_skill("skill-seed", "hash-seed"), false)
        .unwrap();

    let exe = std::env::current_exe().unwrap();
    let mut kids = Vec::new();
    for mode in ["ADD_A", "ADD_B", "REMOVE_SEED"] {
        kids.push(
            Command::new(&exe)
                .env("SR_M1_MIXED_WORKER", mode)
                .env("SR_M1_ROOT", root.to_str().unwrap())
                .args([
                    "--exact",
                    "test_m1_concurrent_add_and_remove_across_processes",
                ])
                .spawn()
                .unwrap(),
        );
    }
    for mut k in kids {
        assert!(k.wait().unwrap().success());
    }

    let ids: Vec<String> = tracker
        .list_skills()
        .unwrap()
        .into_iter()
        .map(|s| s.skill_id)
        .collect();
    assert!(ids.contains(&"skill-a".to_string()));
    assert!(ids.contains(&"skill-b".to_string()));
    assert!(!ids.contains(&"skill-seed".to_string()));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_m1_lock_contention_timeout_and_process_kill_recovery() {
    if let Ok(mode) = std::env::var("SR_M1_LOCK_HOLDER") {
        let root = std::env::var("SR_M1_ROOT").unwrap();
        let tracker = InstalledTracker::new(&root);
        let ready_file = Path::new(&root).join("lock_held");
        tracker
            .with_exclusive_lock(|| {
                std::fs::write(&ready_file, b"1").unwrap();
                if mode == "HOLD_1S" {
                    std::thread::sleep(Duration::from_secs(2));
                } else {
                    std::thread::sleep(Duration::from_secs(30));
                }
                Ok(())
            })
            .unwrap();
        return;
    }

    let root = std::env::temp_dir().join(format!("sr_m1_lock_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let exe = std::env::current_exe().unwrap();
    let mut holder = Command::new(&exe)
        .env("SR_M1_LOCK_HOLDER", "HOLD_FOREVER")
        .env("SR_M1_ROOT", root.to_str().unwrap())
        .args([
            "--exact",
            "test_m1_lock_contention_timeout_and_process_kill_recovery",
        ])
        .spawn()
        .unwrap();

    wait_for_file(&root.join("lock_held"), Duration::from_secs(5));

    // 1. Contention with short timeout must fail with LockTimeout
    let short_tracker = InstalledTracker::new(&root).with_lock_timeout(Duration::from_millis(120));
    let err = short_tracker
        .record_installation(dummy_skill("blocked", "h"), false)
        .unwrap_err();
    assert!(
        matches!(err, LifecycleError::LockTimeout(_)),
        "Expected LockTimeout, got {:?}",
        err
    );
    let verify_err = short_tracker.verify_skills().unwrap_err();
    assert!(
        matches!(verify_err, LifecycleError::LockTimeout(_)),
        "Expected shared LockTimeout during exclusive write, got {:?}",
        verify_err
    );

    // 2. Kill holder abruptly -> OS releases advisory lock; next process succeeds immediately
    holder.kill().unwrap();
    let _ = holder.wait();

    let ok_tracker = InstalledTracker::new(&root).with_lock_timeout(Duration::from_secs(2));
    ok_tracker
        .record_installation(dummy_skill("after-kill", "h"), false)
        .unwrap();
    assert_eq!(ok_tracker.list_skills().unwrap().len(), 1);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_m1_crash_recovery_prepared_and_committed_and_idempotent() {
    let root = std::env::temp_dir().join(format!("sr_m1_crash_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let skills_base = root.join(".agents/skills");
    std::fs::create_dir_all(&skills_base).unwrap();

    let tracker = InstalledTracker::new(&root);

    // 1. Crash in Prepared state after backup + replace, BEFORE ledger commit
    let dest = skills_base.join("my-skill");
    let backup = skills_base.join(".backup.tx1");
    let staging = skills_base.join(".staging.tx1");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(backup.join("SKILL.md"), "---\nname: my-skill\n---\n# Old\n").unwrap();
    std::fs::write(
        dest.join("SKILL.md"),
        "---\nname: my-skill\n---\n# Uncommitted New\n",
    )
    .unwrap();
    let old_hash = compute_directory_sha256(&backup).unwrap();
    let new_hash = compute_directory_sha256(&dest).unwrap();
    tracker
        .record_installation(dummy_skill("my-skill", &old_hash), false)
        .unwrap();

    std::fs::write(
        tracker.tx_intent_path(),
        serde_json::json!({
            "tx_id": "tx1",
            "stage": "Prepared",
            "skill_id": "my-skill",
            "dest_rel_dir": ".agents/skills/my-skill",
            "staging_rel_dir": ".agents/skills/.staging.tx1",
            "backup_rel_dir": ".agents/skills/.backup.tx1",
            "had_existing_dir": true,
            "expected_hash": new_hash
        })
        .to_string(),
    )
    .unwrap();

    // Recover restores backup -> dest and cleans up staging & tx intent
    tracker.recover().unwrap();
    assert!(!tracker.tx_intent_path().exists());
    assert!(!backup.exists());
    assert!(!staging.exists());
    assert_eq!(compute_directory_sha256(&dest).unwrap(), old_hash);
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    // Idempotent second recover()
    tracker.recover().unwrap();
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    // 2. Crash in Committed state before backup cleanup
    let backup2 = skills_base.join(".backup.tx2");
    std::fs::create_dir_all(&backup2).unwrap();
    std::fs::write(backup2.join("SKILL.md"), "old-backup").unwrap();
    std::fs::write(
        tracker.tx_intent_path(),
        serde_json::json!({
            "tx_id": "tx2",
            "stage": "Committed",
            "skill_id": "my-skill",
            "dest_rel_dir": ".agents/skills/my-skill",
            "staging_rel_dir": ".agents/skills/.staging.tx2",
            "backup_rel_dir": ".agents/skills/.backup.tx2",
            "had_existing_dir": true,
            "expected_hash": old_hash
        })
        .to_string(),
    )
    .unwrap();

    tracker.recover().unwrap();
    assert!(!tracker.tx_intent_path().exists());
    assert!(!backup2.exists());
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    let _ = std::fs::remove_dir_all(&root);
}
