use skill_lifecycle::{InstalledSkill, InstalledTracker};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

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
    }
}

fn wait_for_file(path: &Path, timeout: Duration) {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > timeout {
            panic!("Timed out waiting for barrier file {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn test_m0_repro_concurrent_ledger_lost_update() {
    if let Ok(worker_id) = std::env::var("SR_M0_WORKER") {
        let root = std::env::var("SR_M0_ROOT").unwrap();
        let barrier_dir = Path::new(&root).join("barriers");
        let tracker = InstalledTracker::new(&root);

        // Both workers load the initial empty ledger before either commits
        let mut ledger = tracker.load_ledger().unwrap();
        std::fs::write(barrier_dir.join(format!("loaded_{}", worker_id)), b"1").unwrap();
        wait_for_file(&barrier_dir.join("go_save"), Duration::from_secs(10));

        if worker_id == "B" {
            // Let A finish save_ledger first so B deterministically overwrites A
            wait_for_file(&barrier_dir.join("done_A"), Duration::from_secs(10));
        }

        ledger
            .installed
            .push(dummy_skill(&format!("skill-{}", worker_id)));
        tracker.save_ledger(ledger).unwrap();
        std::fs::write(barrier_dir.join(format!("done_{}", worker_id)), b"1").unwrap();
        return;
    }

    let root = std::env::temp_dir().join(format!("sr_m0_repro_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("barriers")).unwrap();

    let tracker = InstalledTracker::new(&root);
    tracker.save_ledger(tracker.load_ledger().unwrap()).unwrap();

    let exe = std::env::current_exe().unwrap();
    let mut child_a = Command::new(&exe)
        .env("SR_M0_WORKER", "A")
        .env("SR_M0_ROOT", root.to_str().unwrap())
        .args(["--exact", "test_m0_repro_concurrent_ledger_lost_update"])
        .spawn()
        .unwrap();
    let mut child_b = Command::new(&exe)
        .env("SR_M0_WORKER", "B")
        .env("SR_M0_ROOT", root.to_str().unwrap())
        .args(["--exact", "test_m0_repro_concurrent_ledger_lost_update"])
        .spawn()
        .unwrap();

    wait_for_file(&root.join("barriers/loaded_A"), Duration::from_secs(10));
    wait_for_file(&root.join("barriers/loaded_B"), Duration::from_secs(10));
    std::fs::write(root.join("barriers/go_save"), b"1").unwrap();

    assert!(child_a.wait().unwrap().success());
    assert!(child_b.wait().unwrap().success());

    let final_ledger = tracker.load_ledger().unwrap();
    println!(
        "M0 REPRO RESULT: {} entries survived out of 2 concurrent writers ({:?})",
        final_ledger.installed.len(),
        final_ledger
            .installed
            .iter()
            .map(|s| s.skill_id.as_str())
            .collect::<Vec<_>>()
    );
    // On vulnerable M0 unlocked implementation, Worker B overwrites Worker A -> only 1 entry survives!
    assert_eq!(
        final_ledger.installed.len(),
        1,
        "Expected M0 reproducer to demonstrate lost update (1 surviving entry)"
    );
    assert_eq!(final_ledger.installed[0].skill_id, "skill-B");

    let _ = std::fs::remove_dir_all(&root);
}
