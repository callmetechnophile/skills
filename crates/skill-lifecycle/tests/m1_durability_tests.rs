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
        last_tx_id: None,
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

    // 2. Crash in Committed state before backup cleanup (ledger row carries matching last_tx_id)
    let mut committed_skill = dummy_skill("my-skill", &old_hash);
    committed_skill.last_tx_id = Some("tx2".to_string());
    tracker.record_installation(committed_skill, true).unwrap();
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

#[test]
fn test_m1_committed_recovery_rejects_missing_and_non_dir_and_hash_mismatch_preserving_backup() {
    let root = std::env::temp_dir().join(format!("sr_m1_committed_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let skills_base = root.join(".agents/skills");
    std::fs::create_dir_all(&skills_base).unwrap();

    let tracker = InstalledTracker::new(&root);

    // Seed backup with the valid committed directory content & record it in ledger
    let backup = skills_base.join(".backup.tx_comm");
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::write(backup.join("SKILL.md"), "---\nname: comm\n---\n# Valid\n").unwrap();
    let expected_hash = compute_directory_sha256(&backup).unwrap();
    let mut comm_skill = dummy_skill("comm", &expected_hash);
    comm_skill.last_tx_id = Some("tx_comm".to_string());
    tracker.record_installation(comm_skill, false).unwrap();

    let write_committed_tx = || {
        std::fs::write(
            tracker.tx_intent_path(),
            serde_json::json!({
                "tx_id": "tx_comm",
                "stage": "Committed",
                "skill_id": "comm",
                "dest_rel_dir": ".agents/skills/comm",
                "staging_rel_dir": ".agents/skills/.staging.tx_comm",
                "backup_rel_dir": ".agents/skills/.backup.tx_comm",
                "had_existing_dir": true,
                "expected_hash": expected_hash
            })
            .to_string(),
        )
        .unwrap();
    };

    let dest = skills_base.join("comm");

    // 1. Missing destination -> must fail and preserve journal + backup
    write_committed_tx();
    let err_missing = tracker.recover().unwrap_err();
    assert!(matches!(err_missing, LifecycleError::TamperDetected(_)));
    assert!(tracker.tx_intent_path().exists());
    assert!(backup.is_dir());

    // 2. Regular file at destination -> must fail and preserve journal + backup
    std::fs::write(&dest, b"not-a-directory").unwrap();
    let err_file = tracker.recover().unwrap_err();
    assert!(matches!(err_file, LifecycleError::TamperDetected(_)));
    assert!(tracker.tx_intent_path().exists());
    assert!(backup.is_dir());
    std::fs::remove_file(&dest).unwrap();

    // 3. Mismatching destination hash -> must quarantine, fail, and preserve journal + backup
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("SKILL.md"), "# Tampered\n").unwrap();
    let err_mismatch = tracker.recover().unwrap_err();
    assert!(matches!(err_mismatch, LifecycleError::TamperDetected(_)));
    assert!(tracker.tx_intent_path().exists());
    assert!(backup.is_dir());
    assert!(skills_base.join(".quarantine.tx_comm").is_dir());

    // 4. Restore correct destination from backup -> recover() verifies hash and cleans up
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::copy(backup.join("SKILL.md"), dest.join("SKILL.md")).unwrap();
    tracker.recover().unwrap();
    assert!(!tracker.tx_intent_path().exists());
    assert!(!backup.exists());
    assert_eq!(compute_directory_sha256(&dest).unwrap(), expected_hash);
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    // 5. Idempotent follow-up recover()
    tracker.recover().unwrap();
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_m1_child_process_kill_mid_prepared_tx_recovers_backup() {
    if let Ok(mode) = std::env::var("SR_M1_CRASH_WORKER") {
        let root = std::env::var("SR_M1_ROOT").unwrap();
        let tracker = InstalledTracker::new(&root);
        let skills_base = Path::new(&root).join(".agents/skills");
        let dest = skills_base.join("crash-skill");
        let backup = skills_base.join(".backup.tx_kill");
        let staging = skills_base.join(".staging.tx_kill");
        if mode == "CRASH_PREPARED" {
            std::fs::rename(&dest, &backup).unwrap();
            std::fs::create_dir_all(&dest).unwrap();
            std::fs::write(dest.join("SKILL.md"), "# Partial uncommitted\n").unwrap();
            std::fs::create_dir_all(&staging).unwrap();
            std::fs::write(
                tracker.tx_intent_path(),
                serde_json::json!({
                    "tx_id": "tx_kill",
                    "stage": "Prepared",
                    "skill_id": "crash-skill",
                    "dest_rel_dir": ".agents/skills/crash-skill",
                    "staging_rel_dir": ".agents/skills/.staging.tx_kill",
                    "backup_rel_dir": ".agents/skills/.backup.tx_kill",
                    "had_existing_dir": true,
                    "expected_hash": "0".repeat(64)
                })
                .to_string(),
            )
            .unwrap();
            std::fs::write(Path::new(&root).join("crash_ready"), b"1").unwrap();
            std::thread::sleep(Duration::from_secs(30));
        }
        return;
    }

    let root = std::env::temp_dir().join(format!("sr_m1_kill_tx_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let skills_base = root.join(".agents/skills");
    let dest = skills_base.join("crash-skill");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("SKILL.md"), "---\nname: crash-skill\n---\n# V1\n").unwrap();
    let v1_hash = compute_directory_sha256(&dest).unwrap();

    let tracker = InstalledTracker::new(&root);
    tracker
        .record_installation(dummy_skill("crash-skill", &v1_hash), false)
        .unwrap();

    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(&exe)
        .env("SR_M1_CRASH_WORKER", "CRASH_PREPARED")
        .env("SR_M1_ROOT", root.to_str().unwrap())
        .args([
            "--exact",
            "test_m1_child_process_kill_mid_prepared_tx_recovers_backup",
        ])
        .spawn()
        .unwrap();

    wait_for_file(&root.join("crash_ready"), Duration::from_secs(5));
    child.kill().unwrap();
    let _ = child.wait();

    tracker.recover().unwrap();
    assert!(!tracker.tx_intent_path().exists());
    assert!(!skills_base.join(".backup.tx_kill").exists());
    assert!(!skills_base.join(".staging.tx_kill").exists());
    assert_eq!(compute_directory_sha256(&dest).unwrap(), v1_hash);
    assert_eq!(tracker.verify_skills().unwrap().intact, 1);

    let _ = std::fs::remove_dir_all(&root);
}
