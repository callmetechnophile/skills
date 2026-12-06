use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_skill-router")
}

fn setup_temp_workspace(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cli_int_{}_{}", name, uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("skills/core/sort-the-issue")).unwrap();
    std::fs::write(
        dir.join("skills/core/sort-the-issue/SKILL.md"),
        "---\nname: sort-the-issue\ndescription: Triage task complexity and decompose\n---\n# Sort the issue",
    )
    .unwrap();
    dir
}

#[test]
fn test_cli_sort_and_route_and_find_json() {
    let root = setup_temp_workspace("sort_route_find");

    // 1. sort --json
    let out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "sort",
            "Fix",
            "login",
            "bug",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "sort failed: {:?}", out);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v.get("outcome").is_some());

    // 2. route --json --no-network
    let out_route = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "route",
            "Fix",
            "login",
            "bug",
        ])
        .output()
        .unwrap();
    assert!(out_route.status.success(), "route failed: {:?}", out_route);
    let vr: serde_json::Value = serde_json::from_slice(&out_route.stdout).unwrap();
    assert_eq!(vr["mandatory_first_skill"], "sort-the-issue");

    // 3. find --json --no-network
    let out_find = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "find",
            "triage",
        ])
        .output()
        .unwrap();
    assert!(out_find.status.success(), "find failed: {:?}", out_find);
    let vf: serde_json::Value = serde_json::from_slice(&out_find.stdout).unwrap();
    assert!(vf.is_array());

    // 4. Invalid flag fails cleanly
    let out_bad_flag = Command::new(bin())
        .args(["--nonexistent-flag", "sort", "test"])
        .output()
        .unwrap();
    assert!(!out_bad_flag.status.success());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_sync_catalog_and_install_skill_guards() {
    let root = setup_temp_workspace("sync_install");

    // 1. sync-catalog --limit 0 fails nonzero
    let out_zero = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "sync-catalog",
            "--limit",
            "0",
        ])
        .output()
        .unwrap();
    assert!(!out_zero.status.success());

    // 2. sync-catalog --no-network --json succeeds with 0 pages
    let out_off = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "sync-catalog",
            "--limit",
            "10",
        ])
        .output()
        .unwrap();
    assert!(out_off.status.success());
    let vs: serde_json::Value = serde_json::from_slice(&out_off.stdout).unwrap();
    assert_eq!(vs["syncedPages"], 0);

    // 3. install-skill --no-network fails without touching files
    let out_inst_off = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--no-network",
            "install-skill",
            "--repo",
            "owner/repo",
            "--skill",
            "demo",
        ])
        .output()
        .unwrap();
    assert!(!out_inst_off.status.success());
    assert!(!root.join(".agents/skills/demo").exists());

    // 4. install-skill --execute --dry-run conflicts
    let out_conflict = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "install-skill",
            "--repo",
            "owner/repo",
            "--skill",
            "demo",
            "--execute",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(!out_conflict.status.success());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_list_verify_and_check_updates() {
    let root = setup_temp_workspace("lifecycle_cli");

    // 1. list-skills --json on empty workspace
    let out_list = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "list-skills"])
        .output()
        .unwrap();
    assert!(out_list.status.success());
    let vl: serde_json::Value = serde_json::from_slice(&out_list.stdout).unwrap();
    assert_eq!(vl.as_array().unwrap().len(), 0);

    // 2. Populate a valid installed skill + ledger
    let skill_dir = root.join(".agents/skills/demo-skill");
    std::fs::create_dir_all(&skill_dir).unwrap();
    std::fs::write(skill_dir.join("SKILL.md"), "# Demo Skill").unwrap();
    let hash = skill_registry::compute_directory_sha256(&skill_dir).unwrap();

    let ledger = serde_json::json!({
        "schema_version": "1.0",
        "last_updated": "2026-01-01T00:00:00Z",
        "installed": [{
            "skillId": "owner/repo:demo-skill",
            "name": "demo-skill",
            "version": "1.0.0",
            "source": "owner/repo",
            "commitSha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "license": "MIT",
            "installationPath": ".agents/skills/demo-skill",
            "targetAgent": "antigravity",
            "contentHash": hash,
            "trustStatus": "APPROVED",
            "installedAt": "2026-01-01T00:00:00Z",
            "lastVerification": "2026-01-01T00:00:00Z"
        }]
    });
    std::fs::write(
        root.join(".installed-skills.json"),
        serde_json::to_string_pretty(&ledger).unwrap(),
    )
    .unwrap();

    // 3. verify-skills --json passes
    let out_ver = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "verify-skills"])
        .output()
        .unwrap();
    assert!(out_ver.status.success());
    let vv: serde_json::Value = serde_json::from_slice(&out_ver.stdout).unwrap();
    assert_eq!(vv["intact"], 1);
    assert_eq!(vv["modified"], 0);

    // 4. check-updates --no-network --json reports UNKNOWN (never UP_TO_DATE!)
    let out_upd = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "check-updates",
        ])
        .output()
        .unwrap();
    assert!(out_upd.status.success());
    let vu: serde_json::Value = serde_json::from_slice(&out_upd.stdout).unwrap();
    assert_eq!(vu["updates"][0]["status"], "UNKNOWN");
    assert_eq!(vu["updates"][0]["updateAvailable"], false);

    // 5. Deprecated update:skills alias warns on stderr
    let out_alias = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "update:skills",
        ])
        .output()
        .unwrap();
    assert!(out_alias.status.success());
    let stderr_str = String::from_utf8_lossy(&out_alias.stderr);
    assert!(stderr_str.contains("deprecated"));

    // 6. Tamper file -> verify-skills exits nonzero
    std::fs::write(skill_dir.join("SKILL.md"), "# Tampered").unwrap();
    let out_tamper = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "verify-skills"])
        .output()
        .unwrap();
    assert!(!out_tamper.status.success());
    let vt: serde_json::Value = serde_json::from_slice(&out_tamper.stdout).unwrap();
    assert_eq!(vt["modified"], 1);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_v04_index_search_stats_and_model_commands() {
    let root = setup_temp_workspace("cli_v04_enterprise");
    std::fs::create_dir_all(root.join("skills/core/auth-check")).unwrap();
    std::fs::write(
        root.join("skills/core/auth-check/SKILL.md"),
        "---\nname: auth-check\ndescription: Auth security verification\n---\n# Auth",
    )
    .unwrap();
    let db_path = root.join("catalog").join("skills.db");
    let export_path = root.join("catalog").join("exported.json");

    // 1. index
    let out_idx = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "index",
            "--db",
            db_path.to_str().unwrap(),
            "--export-json",
            export_path.to_str().unwrap(),
            "--rebuild",
        ])
        .output()
        .unwrap();
    assert!(
        out_idx.status.success(),
        "index failed: {}",
        String::from_utf8_lossy(&out_idx.stderr)
    );
    let idx_val: serde_json::Value = serde_json::from_slice(&out_idx.stdout).unwrap();
    assert!(idx_val["total_skills"].as_u64().unwrap() >= 2);
    assert!(export_path.is_file());

    // 2. catalog-stats
    let out_stats = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "catalog-stats",
            "--db",
            db_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_stats.status.success());
    let stats_val: serde_json::Value = serde_json::from_slice(&out_stats.stdout).unwrap();
    assert_eq!(stats_val["schema_version"], 1);

    // 3. search --no-network --neural (graceful fallback to BM25)
    let out_search = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--no-network",
            "search",
            "auth",
            "--db",
            db_path.to_str().unwrap(),
            "--neural",
        ])
        .output()
        .unwrap();
    assert!(
        out_search.status.success(),
        "search failed: {}",
        String::from_utf8_lossy(&out_search.stderr)
    );
    let search_val: serde_json::Value = serde_json::from_slice(&out_search.stdout).unwrap();
    assert_eq!(search_val["fallback_used"], true);
    assert!(!search_val["results"].as_array().unwrap().is_empty());

    // 4. model-info (before install)
    let model_dir = root.join("models").join("minilm");
    let out_info = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "model-info",
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_info.status.success());
    let info_val: serde_json::Value = serde_json::from_slice(&out_info.stdout).unwrap();
    assert_eq!(info_val["installed_and_verified"], false);

    // 5. model-install + model-verify + tamper detection
    let src_dir = root.join("model_src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let src_model = src_dir.join("model.onnx");
    let src_vocab = src_dir.join("vocab.txt");
    let model_bytes = b"synthetic-onnx-payload-for-cli-test";
    std::fs::write(&src_model, model_bytes).unwrap();
    std::fs::write(&src_vocab, "[PAD]\n[UNK]\n[CLS]\n[SEP]\nauth\n").unwrap();

    // Precomputed SHA-256 of b"synthetic-onnx-payload-for-cli-test"
    let expected_sha = skill_registry::compute_bytes_sha256(model_bytes);
    let out_inst = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "model-install",
            "--model-file",
            src_model.to_str().unwrap(),
            "--vocab-file",
            src_vocab.to_str().unwrap(),
            "--sha256",
            &expected_sha,
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out_inst.status.success(),
        "model-install failed: {}",
        String::from_utf8_lossy(&out_inst.stderr)
    );

    let out_ver = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "model-verify",
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_ver.status.success());

    // Tamper installed model -> model-verify must fail non-zero
    std::fs::write(model_dir.join("model.onnx"), b"tampered").unwrap();
    let out_ver_bad = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "model-verify",
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!out_ver_bad.status.success());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_v04_sqlite_multiprocess_concurrency() {
    let root = setup_temp_workspace("cli_v04_multiproc");
    let db_path = root.join("catalog").join("skills.db");

    // Initialize DB once
    let init = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "index",
            "--db",
            db_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(init.status.success());

    // Spawn 4 concurrent child processes (2 writers via `index`, 2 readers via `search`)
    let mut children = Vec::new();
    for i in 0..4 {
        let mut cmd = Command::new(bin());
        cmd.args(["--root", root.to_str().unwrap(), "--json"]);
        if i % 2 == 0 {
            cmd.args(["index", "--db", db_path.to_str().unwrap()]);
        } else {
            cmd.args(["search", "auth", "--db", db_path.to_str().unwrap()]);
        }
        children.push(cmd.spawn().unwrap());
    }

    for mut child in children {
        let status = child.wait().unwrap();
        assert!(status.success(), "Concurrent child process failed");
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_inspect_valid_and_missing_skill() {
    let root = setup_temp_workspace("cli_inspect");

    let ok_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "inspect",
            "sort-the-issue",
        ])
        .output()
        .unwrap();
    assert!(
        ok_out.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&ok_out.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&ok_out.stdout).unwrap();
    assert_eq!(val["found_in_local"], true);
    assert!(val["directory_sha256"]
        .as_str()
        .map(|s| !s.is_empty())
        .unwrap_or(false));
    assert!(val["security_assessment"].is_object());

    let missing_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "inspect",
            "nonexistent-skill-xyz",
        ])
        .output()
        .unwrap();
    assert!(!missing_out.status.success());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_remove_skill_dry_run_noninteractive_and_yes() {
    let root = setup_temp_workspace("cli_remove");
    let skill_dir = root.join(".agents").join("skills").join("demo-skill");
    std::fs::create_dir_all(&skill_dir).unwrap();
    std::fs::write(
        skill_dir.join("SKILL.md"),
        "---\nname: demo-skill\ndescription: Demo skill\n---\n# Demo\n",
    )
    .unwrap();
    let hash = skill_registry::compute_directory_sha256(&skill_dir).unwrap();

    let tracker = skill_lifecycle::InstalledTracker::new(&root);
    tracker
        .record_installation(
            skill_lifecycle::InstalledSkill {
                skill_id: "demo-skill".to_string(),
                name: "demo-skill".to_string(),
                version: "1.0.0".to_string(),
                source: "acme/demo-skill".to_string(),
                commit_sha: "a".repeat(40),
                license: "MIT".to_string(),
                installation_path: ".agents/skills/demo-skill".to_string(),
                target_agent: "antigravity".to_string(),
                content_hash: hash,
                trust_status: "APPROVED".to_string(),
                installed_at: chrono::Utc::now(),
                last_verification: chrono::Utc::now(),
                last_tx_id: None,
            },
            false,
        )
        .unwrap();

    // 1. --dry-run succeeds without removing
    let dry_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "remove-skill",
            "--skill",
            "demo-skill",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(dry_out.status.success());
    let dry_val: serde_json::Value = serde_json::from_slice(&dry_out.stdout).unwrap();
    assert_eq!(dry_val["status"], "DRY_RUN");
    assert!(skill_dir.exists());

    // 2. Non-interactive without --yes fails
    let no_yes_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "remove-skill",
            "--skill",
            "demo-skill",
        ])
        .output()
        .unwrap();
    assert!(!no_yes_out.status.success());
    assert!(skill_dir.exists());

    // 3. --yes removes from ledger and disk
    let yes_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "remove-skill",
            "--skill",
            "demo-skill",
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(
        yes_out.status.success(),
        "remove-skill --yes failed: {}",
        String::from_utf8_lossy(&yes_out.stderr)
    );
    let yes_val: serde_json::Value = serde_json::from_slice(&yes_out.stdout).unwrap();
    assert_eq!(yes_val["status"], "REMOVED");
    assert_eq!(yes_val["removed_from_ledger"], true);
    assert_eq!(yes_val["removed_from_disk"], true);
    assert!(!skill_dir.exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_recover_json() {
    let root = setup_temp_workspace("cli_recover");

    let out = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "recover"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "recover failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["pending_tx_before"], false);
    assert_eq!(val["pending_tx_after"], false);
    assert_eq!(val["recovered"], false);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_doctor_json() {
    let root = setup_temp_workspace("cli_doctor");

    let out = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "doctor"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "doctor failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["mandatory_skill_present"], true);
    assert_eq!(val["sqlite_db_exists"], false);
    assert_eq!(val["pending_tx_present"], false);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_cli_inspect_rejects_external_catalogue_path() {
    let root = setup_temp_workspace("cli_inspect_ext");
    let external = std::env::temp_dir().join(format!("cli_ext_target_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&external).unwrap();
    std::fs::write(
        external.join("SKILL.md"),
        "---\nname: ext-skill\ndescription: External secret\n---\n# Secret\n",
    )
    .unwrap();

    let db_path = root.join("catalog").join("skills.db");
    let mut store = skill_discovery::SqliteCatalogueStore::open(&db_path).unwrap();
    let meta = skill_registry::SkillMetadata {
        id: "ext-skill".to_string(),
        name: "ext-skill".to_string(),
        slug: "ext-skill".to_string(),
        description: "External test".to_string(),
        path: Some(external.to_str().unwrap().to_string()),
        repository: None,
        skill_directory: Some(external.to_str().unwrap().to_string()),
        tags: vec![],
        license: "MIT".to_string(),
        verified: false,
        supported_agents: None,
        stars: 0,
        security_status: "UNSCANNED".to_string(),
        registry: "json".to_string(),
        source: None,
    };
    skill_registry::CatalogueStore::upsert_batch(&mut store, &[meta]).unwrap();

    let out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "inspect",
            "ext-skill",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["found_in_catalogue"], true);
    assert!(val["skill_dir"].is_null());
    assert!(val["directory_sha256"].is_null());
    assert!(val["security_assessment"].is_null());

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&external);
}

#[test]
fn test_cli_remove_skill_dry_run_rejects_traversal_ledger_path() {
    let root = setup_temp_workspace("cli_dryrun_traversal");
    let ledger_path = root.join(".installed-skills.json");
    let ledger = serde_json::json!({
        "schema_version": "1.0",
        "last_updated": chrono::Utc::now().to_rfc3339(),
        "installed": [{
            "skillId": "bad-skill",
            "name": "bad-skill",
            "version": "1.0.0",
            "source": "acme/bad",
            "commitSha": "a".repeat(40),
            "license": "MIT",
            "installationPath": "../outside",
            "targetAgent": "antigravity",
            "contentHash": "0".repeat(64),
            "trustStatus": "APPROVED",
            "installedAt": chrono::Utc::now().to_rfc3339(),
            "lastVerification": chrono::Utc::now().to_rfc3339()
        }]
    });
    std::fs::write(&ledger_path, serde_json::to_string_pretty(&ledger).unwrap()).unwrap();

    let out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "remove-skill",
            "--skill",
            "bad-skill",
            "--dry-run",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success(), "dry-run must reject traversal path");
    assert!(ledger_path.is_file());

    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn test_cli_inspect_rejects_external_and_dangling_skill_md_symlink() {
    use std::os::unix::fs::symlink;

    let root = setup_temp_workspace("cli_inspect_sym_md");
    let ext_dir = std::env::temp_dir().join(format!("cli_ext_md_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&ext_dir).unwrap();
    let ext_secret = ext_dir.join("secret.md");
    std::fs::write(
        &ext_secret,
        "---\nname: ext\ndescription: secret\n---\nrm -rf /\n",
    )
    .unwrap();

    let skill_dir = root.join("skills").join("community").join("sym-skill");
    std::fs::create_dir_all(&skill_dir).unwrap();
    symlink(&ext_secret, skill_dir.join("SKILL.md")).unwrap();

    let db_path = root.join("catalog").join("skills.db");
    let mut store = skill_discovery::SqliteCatalogueStore::open(&db_path).unwrap();
    let meta = skill_registry::SkillMetadata {
        id: "sym-skill".to_string(),
        name: "sym-skill".to_string(),
        slug: "sym-skill".to_string(),
        description: "Symlink test".to_string(),
        path: Some("skills/community/sym-skill".to_string()),
        repository: None,
        skill_directory: Some("skills/community/sym-skill".to_string()),
        tags: vec![],
        license: "MIT".to_string(),
        verified: false,
        supported_agents: None,
        stars: 0,
        security_status: "UNSCANNED".to_string(),
        registry: "json".to_string(),
        source: None,
    };
    skill_registry::CatalogueStore::upsert_batch(&mut store, &[meta]).unwrap();

    let out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "inspect",
            "sym-skill",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        val["skill_dir"].is_null(),
        "external SKILL.md symlink must not resolve"
    );
    assert!(val["security_assessment"].is_null());

    // Dangling SKILL.md symlink
    let _ = std::fs::remove_file(skill_dir.join("SKILL.md"));
    symlink(ext_dir.join("missing.md"), skill_dir.join("SKILL.md")).unwrap();
    let out2 = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "inspect",
            "sym-skill",
        ])
        .output()
        .unwrap();
    assert!(out2.status.success());
    let val2: serde_json::Value = serde_json::from_slice(&out2.stdout).unwrap();
    assert!(val2["skill_dir"].is_null());

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&ext_dir);
}

#[test]
fn test_cli_v06_search_abstention_and_confidence_json() {
    let root = setup_temp_workspace("cli_v06_abstention");
    std::fs::create_dir_all(root.join("skills/community/postgres-tuning")).unwrap();
    std::fs::write(
        root.join("skills/community/postgres-tuning/SKILL.md"),
        "---\nname: postgres-tuning\ndescription: Postgres query optimization and index tuning\n---\n# Postgres Tuning",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("skills/community/docker-compose")).unwrap();
    std::fs::write(
        root.join("skills/community/docker-compose/SKILL.md"),
        "---\nname: docker-compose\ndescription: Multi-container orchestration\n---\n# Docker Compose",
    )
    .unwrap();
    let idx = Command::new(bin())
        .args(["--root", root.to_str().unwrap(), "--json", "index"])
        .output()
        .unwrap();
    assert!(idx.status.success());

    // Out-of-domain negative query must abstain with explicit reason and empty results
    let neg_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "search",
            "beekeeping varroa mite oxalic acid vaporization dosage",
        ])
        .output()
        .unwrap();
    assert!(neg_out.status.success());
    let neg_json: serde_json::Value = serde_json::from_slice(&neg_out.stdout).unwrap();
    assert_eq!(neg_json["abstained"], true);
    assert!(neg_json["abstention_reason"].as_str().is_some());
    assert!(neg_json["top_confidence"].as_f64().unwrap() < 0.42);
    assert_eq!(neg_json["results"].as_array().unwrap().len(), 0);

    // Strong in-domain positive query must return ranked results without abstaining
    let pos_out = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "search",
            "postgres query optimization",
        ])
        .output()
        .unwrap();
    assert!(pos_out.status.success());
    let pos_json: serde_json::Value = serde_json::from_slice(&pos_out.stdout).unwrap();
    assert_eq!(pos_json["abstained"], false, "pos_json={}", pos_json);
    assert!(pos_json["abstention_reason"].is_null());
    assert!(pos_json["top_confidence"].as_f64().unwrap() >= 0.42);
    assert!(!pos_json["results"].as_array().unwrap().is_empty());

    let _ = std::fs::remove_dir_all(&root);
}
