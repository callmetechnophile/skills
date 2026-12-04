use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_skill-router")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn create_sample_workspace(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sr_offline_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let s1 = root.join("skills/community/postgres-tuning");
    let s2 = root.join("skills/community/rust-concurrency");
    let core = root.join("skills/core/sort-the-issue");
    std::fs::create_dir_all(&s1).unwrap();
    std::fs::create_dir_all(&s2).unwrap();
    std::fs::create_dir_all(&core).unwrap();
    std::fs::write(
        s1.join("SKILL.md"),
        "---\nname: postgres-tuning\ndescription: PostgreSQL query optimization, indexing, and vacuuming.\n---\n# Postgres\n",
    )
    .unwrap();
    std::fs::write(
        s2.join("SKILL.md"),
        "---\nname: rust-concurrency\ndescription: Rust async tokio lifetimes and memory safety.\n---\n# Rust\n",
    )
    .unwrap();
    std::fs::write(
        core.join("SKILL.md"),
        "---\nname: sort-the-issue\ndescription: Mandatory triage skill.\n---\n# Sort\n",
    )
    .unwrap();
    root
}

#[test]
fn test_offline_missing_and_corrupt_model_fallback_is_honest() {
    let root = create_sample_workspace("fallback");
    let db = root.join("skills.db");

    let idx = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--no-network",
            "--json",
            "index",
            "--db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        idx.status.success(),
        "index failed: {}",
        String::from_utf8_lossy(&idx.stderr)
    );

    // 1. Missing model directory -> honest BM25 fallback, never claims neural
    let missing_dir = root.join("does-not-exist-model");
    let search_missing = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--no-network",
            "--json",
            "search",
            "postgres indexing",
            "--db",
            db.to_str().unwrap(),
            "--neural",
            "--model-path",
            missing_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(search_missing.status.success());
    let val_missing: Value = serde_json::from_slice(&search_missing.stdout).unwrap();
    assert_eq!(val_missing["fallback_used"], true);
    assert_eq!(val_missing["mode_used"], "lexical-bm25");
    assert!(!val_missing["fallback_reason"]
        .as_str()
        .unwrap_or("")
        .is_empty());

    // 2. Corrupt model directory -> model-verify fails & search falls back honestly
    let corrupt_dir = root.join("corrupt-model");
    std::fs::create_dir_all(&corrupt_dir).unwrap();
    std::fs::write(corrupt_dir.join("model.onnx"), b"corrupt-bytes").unwrap();
    std::fs::write(
        corrupt_dir.join("vocab.txt"),
        "[PAD]\n[UNK]\n[CLS]\n[SEP]\n",
    )
    .unwrap();
    std::fs::write(
        corrupt_dir.join("model-manifest.json"),
        serde_json::json!({
            "model_id": "sentence-transformers/all-MiniLM-L6-v2",
            "revision": "1110a243fdf4706b3f48f1d95db1a4f5529b4d41",
            "license": "Apache-2.0",
            "sha256": "0".repeat(64),
            "dims": 384,
            "max_seq_len": 256,
            "tokenizer_type": "wordpiece",
            "model_file": "model.onnx",
            "vocab_file": "vocab.txt"
        })
        .to_string(),
    )
    .unwrap();

    let verify_corrupt = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--json",
            "model-verify",
            "--model-path",
            corrupt_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!verify_corrupt.status.success());

    let search_corrupt = Command::new(bin())
        .args([
            "--root",
            root.to_str().unwrap(),
            "--no-network",
            "--json",
            "search",
            "postgres indexing",
            "--db",
            db.to_str().unwrap(),
            "--neural",
            "--model-path",
            corrupt_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(search_corrupt.status.success());
    let val_corrupt: Value = serde_json::from_slice(&search_corrupt.stdout).unwrap();
    assert_eq!(val_corrupt["fallback_used"], true);
    assert_eq!(val_corrupt["mode_used"], "lexical-bm25");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "requires installed local all-MiniLM-L6-v2 model, --features onnx, and ORT_DYLIB_PATH"]
fn test_live_offline_onnx_inference_and_determinism() {
    let repo = repo_root();
    let model_dir = repo.join(".skill-router/models/all-MiniLM-L6-v2");
    assert!(
        model_dir.exists(),
        "Installed model missing at {}",
        model_dir.display()
    );

    // 1. Verify model manifest & immutable revision
    let verify = Command::new(bin())
        .args([
            "--root",
            repo.to_str().unwrap(),
            "--json",
            "model-verify",
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(verify.status.success());
    let manifest: Value = serde_json::from_slice(&verify.stdout).unwrap();
    assert_eq!(
        manifest["revision"],
        "1110a243fdf4706b3f48f1d95db1a4f5529b4d41"
    );

    // 2. Index isolated temp workspace offline
    let ws = create_sample_workspace("live_det");
    let db = ws.join("live_offline.db");
    let idx = Command::new(bin())
        .args([
            "--root",
            ws.to_str().unwrap(),
            "--no-network",
            "--json",
            "index",
            "--db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(idx.status.success());

    // 3. Run live ONNX inference twice in separate subprocesses with offline env guards
    let mut outputs = Vec::new();
    for _ in 0..2 {
        let out = Command::new(bin())
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env("NO_PROXY", "*")
            .args([
                "--root",
                ws.to_str().unwrap(),
                "--no-network",
                "--json",
                "search",
                "database query plan tuning",
                "--db",
                db.to_str().unwrap(),
                "--neural",
                "--model-path",
                model_dir.to_str().unwrap(),
                "--limit",
                "2",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "offline neural search failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let val: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(val["fallback_used"], false);
        assert!(val["mode_used"]
            .as_str()
            .unwrap_or("")
            .contains("sentence-transformers/all-MiniLM-L6-v2"));
        let results = val["results"].as_array().unwrap();
        assert!(!results.is_empty());
        assert_eq!(results[0]["skill"]["id"], "postgres-tuning");
        let sem = results[0]["scoreBreakdown"]["raw_metrics"]["semantic"]
            .as_f64()
            .unwrap();
        assert!(
            sem > 0.1,
            "expected positive semantic similarity, got {}",
            sem
        );
        outputs.push(val);
    }

    // 4. Deterministic output within 1e-5 tolerance
    let r0 = &outputs[0]["results"][0];
    let r1 = &outputs[1]["results"][0];
    let s0 = r0["relevanceScore"].as_f64().unwrap();
    let s1 = r1["relevanceScore"].as_f64().unwrap();
    assert!(
        (s0 - s1).abs() < 1e-5,
        "non-deterministic score: {} vs {}",
        s0,
        s1
    );

    // 5. Missing ORT shared library in offline mode -> explicit fallback, never misrepresents BM25 as neural
    let nonexistent_ort = if cfg!(windows) {
        r"C:\nonexistent\missing_onnxruntime.dll"
    } else {
        "/nonexistent/libonnxruntime.so"
    };
    let missing_ort = Command::new(bin())
        .env("ORT_DYLIB_PATH", nonexistent_ort)
        .env("HF_HUB_OFFLINE", "1")
        .args([
            "--root",
            ws.to_str().unwrap(),
            "--no-network",
            "--json",
            "search",
            "postgres tuning",
            "--db",
            db.to_str().unwrap(),
            "--neural",
            "--model-path",
            model_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        missing_ort.status.success(),
        "missing ORT search failed: {}",
        String::from_utf8_lossy(&missing_ort.stderr)
    );
    let val_missing_ort: Value = serde_json::from_slice(&missing_ort.stdout).unwrap();
    assert_eq!(val_missing_ort["fallback_used"], true);
    assert_eq!(val_missing_ort["mode_used"], "lexical-bm25");

    let _ = std::fs::remove_dir_all(&ws);
}
