use clap::{Parser, Subcommand};
use router_core::{EnterpriseSearchOptions, RouteOptions, SkillRouter};
use serde::Serialize;
use skill_discovery::DirectoryResolver;
use skill_lifecycle::{InstallOptions, InstalledTracker};
use skill_ranking::{
    ModelManager, ModelManifest, DEFAULT_EMBEDDING_DIMS, DEFAULT_MODEL_ID, MAX_SEQ_LEN,
};
use skill_registry::{CatalogFilter, CatalogueStore, IndexBuilder};
use std::path::PathBuf;
use std::process;

#[derive(Parser, Debug)]
#[command(
    name = "skill-router",
    author,
    version,
    about = "Automatic Agent Skill Router V0.3"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Task description when using default route command
    #[arg(trailing_var_arg = true)]
    task_words: Vec<String>,

    /// Workspace root directory
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,

    /// Output as JSON
    #[arg(long, global = true)]
    json: bool,

    /// Execution workflow mode (auto, single, multi)
    #[arg(long, global = true, default_value = "auto")]
    workflow: String,

    /// Target agent runtime environment
    #[arg(long, global = true, default_value = "antigravity")]
    agent: String,

    /// Disable remote network requests
    #[arg(long, global = true)]
    no_network: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Execute mandatory sort-the-issue triage
    Sort {
        /// Task description to analyze
        #[arg(required = true)]
        task: Vec<String>,
        #[arg(long, default_value = "auto")]
        workflow: String,
    },
    /// Route task through triage, ranking, security, and activation planning
    Route {
        /// Task description to route
        #[arg(required = true)]
        task: Vec<String>,
        #[arg(long, default_value = "auto")]
        workflow: String,
        #[arg(long, default_value = "antigravity")]
        agent: String,
        #[arg(long)]
        no_network: bool,
    },
    /// Find and rank skills across local and remote registries
    Find {
        /// Search query
        #[arg(required = true)]
        query: Vec<String>,
        #[arg(long, default_value = "antigravity")]
        agent: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Synchronize skills directory catalog
    #[command(alias = "sync:catalog")]
    SyncCatalog {
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long)]
        reset: bool,
        /// Also persist synced skills into SQLite catalogue DB
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Index local and JSON skills into SQLite FTS5 catalogue
    Index {
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long)]
        import_json: Option<PathBuf>,
        #[arg(long)]
        export_json: Option<PathBuf>,
        #[arg(long)]
        rebuild: bool,
    },
    /// Search SQLite FTS5 catalogue with bounded hybrid/neural reranking
    Search {
        #[arg(required = true)]
        query: Vec<String>,
        #[arg(long)]
        db: Option<PathBuf>,
        #[arg(long, default_value = "antigravity")]
        agent: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long)]
        neural: bool,
        #[arg(long)]
        no_neural: bool,
        #[arg(long)]
        ngram: bool,
        #[arg(long)]
        model_path: Option<PathBuf>,
    },
    /// Show SQLite catalogue and index statistics
    CatalogStats {
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Show local ONNX embedding model configuration and installation status
    ModelInfo {
        #[arg(long)]
        model_path: Option<PathBuf>,
    },
    /// Verify local ONNX model manifest and SHA-256 checksum
    ModelVerify {
        #[arg(long)]
        model_path: Option<PathBuf>,
    },
    /// Install a local ONNX model and vocab explicitly after SHA-256 verification
    ModelInstall {
        #[arg(long)]
        model_file: PathBuf,
        #[arg(long)]
        vocab_file: PathBuf,
        #[arg(long)]
        sha256: String,
        #[arg(long, default_value = DEFAULT_MODEL_ID)]
        model_id: String,
        #[arg(long, default_value_t = DEFAULT_EMBEDDING_DIMS)]
        dims: usize,
        #[arg(long)]
        model_path: Option<PathBuf>,
    },
    /// Install skill from upstream repository (dry-run by default unless --execute is passed)
    #[command(alias = "install:skill")]
    InstallSkill {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        skill: String,
        #[arg(long, default_value = "antigravity")]
        agent: String,
        /// Execute installation and write files/ledger
        #[arg(long)]
        execute: bool,
        /// Preview installation plan without modifying files (default)
        #[arg(long)]
        dry_run: bool,
        /// Confirm installation of RESTRICTED skills or overwrite of modified skills
        #[arg(long)]
        force: bool,
    },
    /// List installed skills from persistent ledger
    #[command(alias = "list:skills")]
    ListSkills {},
    /// Verify cryptographic integrity of installed skills
    #[command(alias = "verify:skills")]
    VerifySkills {},
    /// Check upstream repositories for available updates (read-only; does not install)
    #[command(visible_alias = "update-skills", alias = "update:skills")]
    CheckUpdates {},
}

fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let serialized = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Failed to serialize JSON output: {}", e))?;
    println!("{}", serialized);
    Ok(())
}

#[tokio::main]
async fn main() {
    let raw_args: Vec<String> = std::env::args().collect();
    let used_deprecated_update_alias = raw_args
        .iter()
        .any(|a| a == "update:skills" || a == "update-skills");

    // Normalize legacy colon aliases before clap parsing
    let normalized_args: Vec<String> = raw_args
        .into_iter()
        .map(|a| match a.as_str() {
            "sync:catalog" => "sync-catalog".to_string(),
            "install:skill" => "install-skill".to_string(),
            "list:skills" => "list-skills".to_string(),
            "verify:skills" => "verify-skills".to_string(),
            "update:skills" => "check-updates".to_string(),
            _ => a,
        })
        .collect();

    let cli = match Cli::try_parse_from(&normalized_args) {
        Ok(c) => c,
        Err(e) => e.exit(),
    };

    if used_deprecated_update_alias {
        eprintln!(
            "Warning: 'update-skills' / 'update:skills' is a deprecated alias for 'check-updates' (check-only; does not install updates)."
        );
    }

    let root_dir = cli.root.clone();
    let router = SkillRouter::new(&root_dir, cli.no_network);

    let result: Result<(), String> = match cli.command {
        Some(Commands::Sort { task, workflow }) => {
            let task_str = task.join(" ");
            match router.sort(&task_str, Some(&workflow)) {
                Ok(triage) => {
                    if cli.json {
                        print_json(&triage)
                    } else {
                        println!("=== SORT-THE-ISSUE TRIAGE ===");
                        println!("Outcome: {}", triage.outcome);
                        println!("Class: {}", triage.class.join(", "));
                        println!(
                            "Complexity: {:?} (Score: {}/10)",
                            triage.complexity.band, triage.complexity.total_score
                        );
                        println!("Recommended Workflow: {}", triage.workflow);
                        println!("Work Packages ({}):", triage.work_packages.len());
                        for wp in &triage.work_packages {
                            println!(
                                "  - [{}] {} (Deps: {})",
                                wp.id,
                                wp.title,
                                if wp.dependencies.is_empty() {
                                    "none".to_string()
                                } else {
                                    wp.dependencies.join(", ")
                                }
                            );
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(e.to_string()),
            }
        }
        Some(Commands::Route {
            task,
            workflow,
            agent,
            no_network,
        }) => {
            let task_str = task.join(" ");
            let options = RouteOptions {
                workflow: Some(workflow),
                agent,
                no_network: no_network || cli.no_network,
                local_only: false,
                strict_compatibility: true,
            };
            match router.route(&task_str, &options).await {
                Ok(route_res) => {
                    if cli.json {
                        print_json(&route_res)
                    } else {
                        println!("=== AUTOMATIC SKILL ROUTER V0.3 ===");
                        println!("Task: {}", route_res.triage.outcome);
                        println!("Mandatory First Skill: {}", route_res.mandatory_first_skill);
                        println!(
                            "Complexity: {:?} (Score: {}/10)",
                            route_res.triage.complexity.band,
                            route_res.triage.complexity.total_score
                        );
                        println!("Workflow: {}", route_res.routing.workflow);
                        if let Some(plan) = &route_res.execution_plan {
                            println!("Execution Mode: {}", plan.selected_mode);
                            if let Some(notice) = &plan.downgrade_notice {
                                println!("Notice: {}", notice);
                            }
                        }
                        println!("\nActivations:");
                        for act in &route_res.activation.activations {
                            println!(
                                "  - [{}] {} (Package: {}, Trust: {})",
                                act.status, act.skill_name, act.work_package_id, act.trust_status
                            );
                        }
                        if !route_res.activation.failures.is_empty() {
                            println!("\nBlocked / Unresolved:");
                            for f in &route_res.activation.failures {
                                println!(
                                    "  - [{}] {}: {}",
                                    f.status,
                                    f.skill_name,
                                    f.message.as_deref().unwrap_or("")
                                );
                            }
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(e.to_string()),
            }
        }
        Some(Commands::Find {
            query,
            agent,
            limit,
        }) => {
            let q_str = query.join(" ");
            match router.find(&q_str, &agent, limit).await {
                Ok(ranked) => {
                    if cli.json {
                        print_json(&ranked)
                    } else {
                        println!("=== Discovered Skills for '{}' ===", q_str);
                        for r in ranked {
                            println!(
                                "- {} (Score: {}, Security: {})",
                                r.skill.name, r.relevance_score, r.security_result
                            );
                            println!("  {}", r.skill.description);
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(e.to_string()),
            }
        }
        Some(Commands::SyncCatalog { limit, reset, db }) => {
            match router.remote_registry.sync_catalog(limit, reset).await {
                Ok(result) => {
                    if let Some(db_path) = db {
                        let mut store = router
                            .open_sqlite_store(Some(&db_path))
                            .map_err(|e| format!("Failed to open SQLite store: {}", e));
                        if let Ok(ref mut st) = store {
                            let idx = router.remote_registry.load_index_checked();
                            if let Ok(loaded) = idx {
                                let _ = st.upsert_batch(&loaded.skills);
                            }
                        }
                    }
                    if cli.json {
                        print_json(&result)
                    } else {
                        println!(
                            "Registry sync complete: {} skills indexed across {} page(s).",
                            result.total_indexed, result.synced_pages
                        );
                        if !result.complete {
                            println!(
                                "Partial sync saved at next offset {}. Re-run sync-catalog to resume.",
                                result.next_offset
                            );
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(format!("Sync error: {}", e)),
            }
        }
        Some(Commands::InstallSkill {
            repo,
            skill,
            agent,
            execute,
            dry_run,
            force,
        }) => {
            if execute && dry_run {
                Err("Cannot specify both --execute and --dry-run.".to_string())
            } else {
                let api_base = std::env::var("SKILL_ROUTER_GITHUB_API_BASE")
                    .unwrap_or_else(|_| "https://api.github.com".to_string());
                let resolver = DirectoryResolver::with_config(api_base, 15, cli.no_network);
                let resolution = resolver
                    .resolve_skill_directory(&repo, &skill, None, None)
                    .await;
                if !resolution.success {
                    if cli.json {
                        let _ = print_json(&resolution);
                    }
                    Err(resolution
                        .message
                        .unwrap_or_else(|| "Directory resolution failed.".to_string()))
                } else {
                    let exact_dir = resolution.exact_directory.unwrap_or_default();
                    let install_cmd = resolution.install_command.unwrap_or_default();

                    if !execute || dry_run {
                        if cli.json {
                            let preview = serde_json::json!({
                                "status": "DRY_RUN",
                                "repository": repo,
                                "targetSkill": skill,
                                "exactDirectory": exact_dir,
                                "installCommand": install_cmd,
                                "targetAgent": agent,
                                "license": "UNSPECIFIED",
                                "action": "Re-run with --execute to perform installation."
                            });
                            print_json(&preview)
                        } else {
                            println!("=== Skill Installation Plan (Dry Run) ===");
                            println!("Repository: {}", repo);
                            println!("Requested Skill: {}", skill);
                            println!("Resolved Directory: {}", exact_dir);
                            println!("Target Agent: {}", agent);
                            println!("Install Command: {}", install_cmd);
                            println!("License: UNSPECIFIED (verify upstream before executing)");
                            println!("\nDry run only. Re-run with --execute after reviewing the upstream source.");
                            Ok(())
                        }
                    } else {
                        let ledger_path = root_dir.join(".installed-skills.json");
                        let tracker = InstalledTracker::with_config(
                            &root_dir,
                            &ledger_path,
                            "https://api.github.com",
                            "https://raw.githubusercontent.com",
                            15,
                            cli.no_network,
                        );
                        let options = InstallOptions {
                            repo,
                            skill,
                            agent,
                            force,
                            ..Default::default()
                        };

                        match tracker.install_skill(&options).await {
                            Ok(installed) => {
                                if cli.json {
                                    print_json(&installed)
                                } else {
                                    println!(
                                        "\nSkill '{}' successfully installed and recorded in .installed-skills.json.",
                                        installed.name
                                    );
                                    println!("  Path: {}", installed.installation_path);
                                    println!("  Commit SHA: {}", installed.commit_sha);
                                    println!("  Directory SHA-256: {}", installed.content_hash);
                                    println!("  Trust Status: {}", installed.trust_status);
                                    Ok(())
                                }
                            }
                            Err(e) => Err(format!("Error during installation: {}", e)),
                        }
                    }
                }
            }
        }
        Some(Commands::ListSkills {}) => {
            let tracker = InstalledTracker::new(&root_dir);
            match tracker.list_skills() {
                Ok(skills) => {
                    if cli.json {
                        print_json(&skills)
                    } else if skills.is_empty() {
                        println!("No skills currently recorded in .installed-skills.json.");
                        Ok(())
                    } else {
                        println!("=== Installed Skills ({}) ===", skills.len());
                        for s in skills {
                            println!(
                                "- {} (Source: {}, Version: {}, Commit: {})",
                                s.name, s.source, s.version, s.commit_sha
                            );
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(format!("Error loading ledger: {}", e)),
            }
        }
        Some(Commands::VerifySkills {}) => {
            let tracker = InstalledTracker::new(&root_dir);
            match tracker.verify_skills() {
                Ok(report) => {
                    let has_failures = report.modified > 0 || report.missing > 0;
                    if cli.json {
                        if let Err(e) = print_json(&report) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                    } else {
                        println!("=== Skill Integrity Report ===");
                        println!(
                            "Total: {}, Intact: {}, Modified: {}, Missing: {}",
                            report.total, report.intact, report.modified, report.missing
                        );
                        for d in &report.details {
                            println!(
                                "- [{}]: {} ({})",
                                d.status,
                                d.name,
                                if d.verified { "Passed" } else { "Failed" }
                            );
                        }
                    }
                    if has_failures {
                        process::exit(1);
                    }
                    Ok(())
                }
                Err(e) => Err(format!("Error verifying skills: {}", e)),
            }
        }
        Some(Commands::CheckUpdates {}) => {
            let ledger_path = root_dir.join(".installed-skills.json");
            let tracker = InstalledTracker::with_config(
                &root_dir,
                &ledger_path,
                "https://api.github.com",
                "https://raw.githubusercontent.com",
                15,
                cli.no_network,
            );
            match tracker.check_for_updates().await {
                Ok(updates) => {
                    if cli.json {
                        let payload = serde_json::json!({
                            "total": updates.len(),
                            "updates": updates
                        });
                        print_json(&payload)
                    } else if updates.is_empty() {
                        println!("No installed skills tracked.");
                        Ok(())
                    } else {
                        println!("=== INSTALLED SKILLS UPDATE STATUS (CHECK ONLY) ===");
                        for u in &updates {
                            println!(
                                "- {} (Source: {}, Current SHA: {}, Latest SHA: {}) -> {}",
                                u.name,
                                u.source,
                                u.current_commit_sha,
                                u.latest_commit_sha.as_deref().unwrap_or("UNKNOWN"),
                                u.status
                            );
                        }
                        Ok(())
                    }
                }
                Err(e) => Err(format!("Error checking updates: {}", e)),
            }
        }
        Some(Commands::Index {
            db,
            import_json,
            export_json,
            rebuild,
        }) => (|| -> Result<(), String> {
            let mut store = router
                .open_sqlite_store(db.as_deref())
                .map_err(|e| e.to_string())?;
            let local_skills = router.local_registry.get_all_skills();
            let local_count = store
                .upsert_batch(&local_skills)
                .map_err(|e| e.to_string())?;
            let mut imported_count = 0usize;
            let json_src = import_json
                .unwrap_or_else(|| cli.root.join("catalog").join("skillsdirectory-index.json"));
            if json_src.is_file() {
                imported_count = store
                    .import_json_index(&json_src)
                    .map_err(|e| e.to_string())?;
            }
            let rebuilt_count = if rebuild {
                store.rebuild_corrupted_index().map_err(|e| e.to_string())?
            } else {
                0
            };
            let exported_count = if let Some(exp_path) = export_json {
                store
                    .export_json_index(&exp_path, "local-sqlite-export")
                    .map_err(|e| e.to_string())?
            } else {
                0
            };
            let stats = store.stats().map_err(|e| e.to_string())?;
            #[derive(Serialize)]
            struct IndexSummary {
                local_indexed: usize,
                json_imported: usize,
                rebuilt_docs: usize,
                exported_docs: usize,
                total_skills: usize,
                db_size_bytes: u64,
            }
            let summary = IndexSummary {
                local_indexed: local_count,
                json_imported: imported_count,
                rebuilt_docs: rebuilt_count,
                exported_docs: exported_count,
                total_skills: stats.total_skills,
                db_size_bytes: stats.db_size_bytes,
            };
            if cli.json {
                print_json(&summary)
            } else {
                println!(
                    "Indexed {} local + {} JSON skills (Total in SQLite: {}, DB size: {} bytes)",
                    summary.local_indexed,
                    summary.json_imported,
                    summary.total_skills,
                    summary.db_size_bytes
                );
                Ok(())
            }
        })(),
        Some(Commands::Search {
            query,
            db,
            agent,
            limit,
            neural,
            no_neural,
            ngram,
            model_path,
        }) => (|| -> Result<(), String> {
            let q_str = query.join(" ");
            let opts = EnterpriseSearchOptions {
                db_path: db,
                model_dir: model_path,
                agent,
                limit,
                candidate_limit: 200,
                use_neural: neural && !no_neural,
                use_ngram: ngram,
                neural_weight: 0.35,
                filter: CatalogFilter::default(),
            };
            let res = router
                .search_catalogue(&q_str, &opts)
                .map_err(|e| e.to_string())?;
            if cli.json {
                print_json(&res)
            } else {
                println!(
                    "=== SQLite Catalogue Search '{}' (mode: {}, candidates: {}) ===",
                    res.query, res.mode_used, res.candidates_evaluated
                );
                if let Some(reason) = &res.fallback_reason {
                    println!("Fallback notice: {}", reason);
                }
                for r in &res.results {
                    println!(
                        "- {} (Score: {:.4}, Trust: {})",
                        r.skill.name, r.relevance_score, r.skill.security_status
                    );
                }
                Ok(())
            }
        })(),
        Some(Commands::CatalogStats { db }) => (|| -> Result<(), String> {
            let store = router
                .open_sqlite_store(db.as_deref())
                .map_err(|e| e.to_string())?;
            let stats = store.stats().map_err(|e| e.to_string())?;
            if cli.json {
                print_json(&stats)
            } else {
                println!("=== SQLite Catalogue Stats ===");
                println!("Schema Version: {}", stats.schema_version);
                println!("Total Skills:   {}", stats.total_skills);
                println!("Repositories:   {}", stats.total_repositories);
                println!("Distinct Tags:  {}", stats.total_tags);
                println!(
                    "FTS5 Indexed:   {} ({})",
                    stats.fts_indexed_skills, stats.index_status
                );
                println!("Embedded:       {}", stats.embedded_skills);
                println!("DB Size Bytes:  {}", stats.db_size_bytes);
                Ok(())
            }
        })(),
        Some(Commands::ModelInfo { model_path }) => {
            let dir = model_path.unwrap_or_else(|| ModelManager::default_model_dir(&cli.root));
            let verify_res = ModelManager::verify_model(&dir);
            #[derive(Serialize)]
            struct ModelInfoOut {
                onnx_feature_enabled: bool,
                default_model_id: String,
                default_dims: usize,
                model_dir: String,
                installed_and_verified: bool,
                manifest: Option<ModelManifest>,
                error: Option<String>,
            }
            let out = match verify_res {
                Ok(m) => ModelInfoOut {
                    onnx_feature_enabled: cfg!(feature = "onnx"),
                    default_model_id: DEFAULT_MODEL_ID.to_string(),
                    default_dims: DEFAULT_EMBEDDING_DIMS,
                    model_dir: dir.display().to_string(),
                    installed_and_verified: true,
                    manifest: Some(m),
                    error: None,
                },
                Err(e) => ModelInfoOut {
                    onnx_feature_enabled: cfg!(feature = "onnx"),
                    default_model_id: DEFAULT_MODEL_ID.to_string(),
                    default_dims: DEFAULT_EMBEDDING_DIMS,
                    model_dir: dir.display().to_string(),
                    installed_and_verified: false,
                    manifest: None,
                    error: Some(e.to_string()),
                },
            };
            if cli.json {
                print_json(&out)
            } else {
                println!("ONNX Feature Compiled: {}", out.onnx_feature_enabled);
                println!(
                    "Default Model:         {} ({} dims)",
                    out.default_model_id, out.default_dims
                );
                println!("Model Directory:       {}", out.model_dir);
                println!("Installed & Verified:  {}", out.installed_and_verified);
                if let Some(err) = out.error {
                    println!("Status Detail:         {}", err);
                }
                Ok(())
            }
        }
        Some(Commands::ModelVerify { model_path }) => (|| -> Result<(), String> {
            let dir = model_path.unwrap_or_else(|| ModelManager::default_model_dir(&cli.root));
            let manifest = ModelManager::verify_model(&dir).map_err(|e| e.to_string())?;
            if cli.json {
                print_json(&manifest)
            } else {
                println!(
                    "Verified model '{}' (dims: {}, sha256: {})",
                    manifest.model_id, manifest.dims, manifest.sha256
                );
                Ok(())
            }
        })(),
        Some(Commands::ModelInstall {
            model_file,
            vocab_file,
            sha256,
            model_id,
            dims,
            model_path,
        }) => (|| -> Result<(), String> {
            let dir = model_path.unwrap_or_else(|| ModelManager::default_model_dir(&cli.root));
            let manifest = ModelManifest {
                model_id,
                revision: "local".to_string(),
                license: "Apache-2.0".to_string(),
                sha256,
                dims,
                max_seq_len: MAX_SEQ_LEN,
                tokenizer_type: "wordpiece".to_string(),
                model_file: "model.onnx".to_string(),
                vocab_file: "vocab.txt".to_string(),
            };
            let installed =
                ModelManager::install_from_local(&model_file, &vocab_file, &manifest, &dir)
                    .map_err(|e| e.to_string())?;
            if cli.json {
                print_json(&installed)
            } else {
                println!(
                    "Installed verified model '{}' to {}",
                    installed.model_id,
                    dir.display()
                );
                Ok(())
            }
        })(),
        None => {
            if cli.task_words.is_empty() {
                eprintln!(
                    "Usage: skill-router [sort|route|find|sync-catalog|install-skill|list-skills|verify-skills|check-updates] \"<task>\" [--json] [--workflow auto|single|multi]"
                );
                process::exit(2);
            }
            let task_str = cli.task_words.join(" ");
            let options = RouteOptions {
                workflow: Some(cli.workflow),
                agent: cli.agent,
                no_network: cli.no_network,
                local_only: false,
                strict_compatibility: true,
            };
            match router.route(&task_str, &options).await {
                Ok(route_res) => {
                    if cli.json {
                        print_json(&route_res)
                    } else {
                        println!("=== AUTOMATIC SKILL ROUTER V0.3 ===");
                        println!("Task: {}", route_res.triage.outcome);
                        println!("Mandatory First Skill: {}", route_res.mandatory_first_skill);
                        println!(
                            "Complexity: {:?} (Score: {}/10)",
                            route_res.triage.complexity.band,
                            route_res.triage.complexity.total_score
                        );
                        println!("Workflow: {}", route_res.routing.workflow);
                        Ok(())
                    }
                }
                Err(e) => Err(e.to_string()),
            }
        }
    };

    if let Err(e) = result {
        eprintln!("Error: {}", e);
        process::exit(1);
    }
}
