use skill_lifecycle::{InstalledSkill, InstalledTracker};
use std::process::Command;

fn dummy_skill(id: &str) -> InstalledSkill {
    InstalledSkill {
        skill_id: id.to_string(),
        name: id.to_string(),
        version: "1.0.0".to_string(),
        source: format!("acme/{}", id),
        commit_sha: "a".repeat(40),
        license: "MIT".to_string(),
        installation_path: format!("skills/community/{}", id),
        target_agent: "antigravity".to_string(),
        content_hash: format!("hash-{}", id),
        trust_status: "APPROVED".to_string(),
        installed_at: chrono::Utc::now(),
        last_verification: chrono::Utc::now(),
        last_tx_id: None,
    }
}

#[test]
fn test_m1_serialized_record_installation_preserves_all_concurrent_writers() {
    if let Ok(worker_id) = std::env::var("SR_M0_WORKER") {
        let root = std::env::var("SR_M0_ROOT").unwrap();
        let tracker = InstalledTracker::new(&root);
        tracker
            .record_installation(dummy_skill(&format!("skill-{}", worker_id)), false)
            .unwrap();
        return;
    }

    let root = std::env::temp_dir().join(format!("sr_m1_ser_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let tracker = InstalledTracker::new(&root);
    tracker.save_ledger(tracker.load_ledger().unwrap()).unwrap();

    let exe = std::env::current_exe().unwrap();
    let mut children = Vec::new();
    for id in ["A", "B", "C", "D"] {
        children.push(
            Command::new(&exe)
                .env("SR_M0_WORKER", id)
                .env("SR_M0_ROOT", root.to_str().unwrap())
                .args([
                    "--exact",
                    "test_m1_serialized_record_installation_preserves_all_concurrent_writers",
                ])
                .spawn()
                .unwrap(),
        );
    }

    for mut c in children {
        assert!(c.wait().unwrap().success());
    }

    let final_ledger = tracker.load_ledger().unwrap();
    assert_eq!(
        final_ledger.installed.len(),
        4,
        "Expected all 4 concurrent writers to survive under M1 advisory locking, got {:?}",
        final_ledger
            .installed
            .iter()
            .map(|s| s.skill_id.as_str())
            .collect::<Vec<_>>()
    );

    let _ = std::fs::remove_dir_all(&root);
}
