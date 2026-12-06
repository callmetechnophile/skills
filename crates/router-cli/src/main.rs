use clap::{Parser, Subcommand};
use router_core::{
    execute_external_bundle, CliConfigOverrides, EnterpriseSearchOptions, LaunchRequest,
    RouteOptions, SkillRouter, SkillRouterConfig,
};
use serde::Serialize;
use skill_discovery::{DirectoryResolver, SqliteCatalogueStore};
use skill_lifecycle::{InstallOptions, InstalledTracker};
use skill_ranking::{ModelManager, ModelManifest, DEFAULT_EMBEDDING_DIMS, DEFAULT_MODEL_ID};
use skill_registry::{
    compute_directory_sha256, CatalogFilter, CatalogueStore, IndexBuilder, SkillMetadata,
};
use skill_security::SecurityAssessment;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Parser, Debug)]
#[command(
    name = "skill-router",
    author,
    version,
    about = "Automatic Agent Skill Router"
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

    /// Path to unified skill-router.config.json
    #[arg(long, global = true)]
    config: Option<PathBuf>,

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
        #[arg(long)]
        workflow: Option<String>,
    },
    /// Route task through triage, ranking, security, and activation planning
    Route {
        /// Task description to route
        #[arg(required = true)]
        task: Vec<String>,
        #[arg(long)]
        workflow: Option<String>,
        #[arg(long)]
        agent: Option<String>,
    },
    /// Find and rank skills across local and remote registries
    Find {
        /// Search query
        #[arg(required = true)]
        query: Vec<String>,
        #[arg(long)]
        agent: Option<String>,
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
        #[arg(long)]
        agent: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long, conflicts_with = "no_neural")]
        neural: bool,
        #[arg(long, conflicts_with = "neural")]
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
        #[arg(long, default_value = "main")]
        revision: String,
        #[arg(long, default_value = "Apache-2.0")]
        license: String,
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
        #[arg(long)]
        agent: Option<String>,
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
    /// Inspect a skill across local registry, installed ledger, and SQLite catalogue
    Inspect {
        /// Skill ID or name to inspect
        skill_id: String,
        /// Optional path to SQLite catalogue database
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Remove an installed skill from the ledger and workspace
    #[command(alias = "uninstall-skill")]
    RemoveSkill {
        /// Skill ID or name to remove
        #[arg(long)]
        skill: String,
        /// Confirm removal without interactive prompt
        #[arg(long, short = 'y')]
        yes: bool,
        /// Preview removal plan without modifying files or ledger
        #[arg(long)]
        dry_run: bool,
    },
    /// Recover any interrupted lifecycle transaction (.skill-router-tx.json)
    Recover {},
    /// Run non-destructive workspace, SQLite, lifecycle, and ONNX diagnostics
    Doctor {},
    /// Validate or display unified skill-router configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Execute an authorized external runtime or bundle (requires allowExternalExecution + --authorize)
    Launch {
        /// Executable path or name
        executable: String,
        /// Explicit authorization flag required before spawning external processes
        #[arg(long)]
        authorize: bool,
        /// Working directory for process execution
        #[arg(long)]
        working_dir: Option<PathBuf>,
        /// Execution timeout in milliseconds
        #[arg(long)]
        timeout_ms: Option<u64>,
        /// Arguments passed directly as an argument array (never shell-interpolated)
        #[arg(last = true)]
        args: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigAction {
    /// Validate skill-router.config.json and resolved configuration
    Validate {},
    /// Show resolved configuration with precedence (CLI > env > config > defaults)
    Show {},
}

struct TermStyle {
    color: bool,
}

impl TermStyle {
    fn detect(json_mode: bool) -> Self {
        Self {
            color: std::io::stdout().is_terminal()
                && std::env::var_os("NO_COLOR").is_none()
                && !json_mode,
        }
    }

    fn wrap(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{}m{}\x1b[0m", code, text)
        } else {
            text.to_string()
        }
    }

    fn heading(&self, text: &str) -> String {
        self.wrap("1;36", text)
    }

    fn ok(&self, text: &str) -> String {
        self.wrap("1;32", text)
    }

    fn warn(&self, text: &str) -> String {
        self.wrap("1;33", text)
    }

    fn err(&self, text: &str) -> String {
        self.wrap("1;31", text)
    }
}

fn validate_skill_md_within_root(root_dir: &Path, skill_md: &Path) -> Option<PathBuf> {
    let canon_root = std::fs::canonicalize(root_dir).ok()?;
    let meta = std::fs::symlink_metadata(skill_md).ok()?;
    if meta.file_type().is_symlink() {
        // Dangling symlinks fail canonicalize() with NotFound and return None;
        // live symlinks resolving outside canon_root are rejected.
        let canon_md = std::fs::canonicalize(skill_md).ok()?;
        if canon_md.starts_with(&canon_root) && canon_md.is_file() {
            Some(canon_md)
        } else {
            None
        }
    } else if meta.file_type().is_file() {
        let canon_md = std::fs::canonicalize(skill_md).ok()?;
        if canon_md.starts_with(&canon_root) {
            Some(canon_md)
        } else {
            None
        }
    } else {
        None
    }
}

fn resolve_skill_dir_on_disk(root_dir: &Path, candidate: &str) -> Option<PathBuf> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return None;
    }
    if p.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::Prefix(_)
                | std::path::Component::RootDir
        )
    }) {
        return None;
    }
    let canon_root = std::fs::canonicalize(root_dir).ok()?;
    let mut cursor = root_dir.to_path_buf();
    for comp in p.components() {
        cursor.push(comp);
        if std::fs::symlink_metadata(&cursor).is_ok() {
            let canon_anc = std::fs::canonicalize(&cursor).ok()?;
            if !canon_anc.starts_with(&canon_root) {
                return None;
            }
        }
    }
    let joined = root_dir.join(p);
    let canon_joined = std::fs::canonicalize(&joined).ok()?;
    if !canon_joined.starts_with(&canon_root) {
        return None;
    }
    if canon_joined.is_dir()
        && validate_skill_md_within_root(root_dir, &canon_joined.join("SKILL.md")).is_some()
    {
        Some(canon_joined)
    } else if canon_joined.is_file()
        && canon_joined.file_name().and_then(|n| n.to_str()) == Some("SKILL.md")
        && validate_skill_md_within_root(root_dir, &joined).is_some()
    {
        canon_joined.parent().map(|parent| parent.to_path_buf())
    } else {
        None
    }
}

fn confirm_removal_with<R: std::io::BufRead, W: std::io::Write>(
    skill_id: &str,
    installation_path: &str,
    reader: &mut R,
    writer: &mut W,
) -> Result<bool, String> {
    write!(
        writer,
        "Remove installed skill '{}' ({})? [y/N]: ",
        skill_id, installation_path
    )
    .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    let mut input = String::new();
    reader.read_line(&mut input).map_err(|e| e.to_string())?;
    let ans = input.trim().to_ascii_lowercase();
    Ok(ans == "y" || ans == "yes")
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
    let style = TermStyle::detect(cli.json);
    let router = SkillRouter::new(&root_dir, cli.no_network);

    let result: Result<(), String> = match cli.command {
        Some(Commands::Sort { task, workflow }) => {
            let task_str = task.join(" ");
            let wf = workflow.unwrap_or_else(|| cli.workflow.clone());
            match router.sort(&task_str, Some(&wf)) {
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
        }) => {
            let task_str = task.join(" ");
            let options = RouteOptions {
                workflow: Some(workflow.unwrap_or_else(|| cli.workflow.clone())),
                agent: agent.unwrap_or_else(|| cli.agent.clone()),
                no_network: cli.no_network,
                local_only: false,
                strict_compatibility: true,
            };
            match router.route(&task_str, &options).await {
                Ok(route_res) => {
                    if cli.json {
                        print_json(&route_res)
                    } else {
                        println!("=== AUTOMATIC SKILL ROUTER ===");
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
            let eff_agent = agent.unwrap_or_else(|| cli.agent.clone());
            match router.find(&q_str, &eff_agent, limit).await {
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
            (async {
                let result = router
                    .remote_registry
                    .sync_catalog(limit, reset)
                    .await
                    .map_err(|e| format!("Sync error: {}", e))?;
                if let Some(db_path) = db {
                    let mut store = router
                        .open_sqlite_store(Some(&db_path))
                        .map_err(|e| format!("Failed to open SQLite store: {}", e))?;
                    let loaded = router
                        .remote_registry
                        .load_index_checked()
                        .map_err(|e| format!("Failed to load synced catalog index: {}", e))?;
                    store
                        .upsert_batch(&loaded.skills)
                        .map_err(|e| format!("Failed to persist synced skills to SQLite: {}", e))?;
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
            })
            .await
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
                    let eff_agent = agent.unwrap_or_else(|| cli.agent.clone());

                    if !execute || dry_run {
                        if cli.json {
                            let preview = serde_json::json!({
                                "status": "DRY_RUN",
                                "repository": repo,
                                "targetSkill": skill,
                                "exactDirectory": exact_dir,
                                "installCommand": install_cmd,
                                "targetAgent": eff_agent,
                                "license": "UNSPECIFIED",
                                "action": "Re-run with --execute to perform installation."
                            });
                            print_json(&preview)
                        } else {
                            println!("=== Skill Installation Plan (Dry Run) ===");
                            println!("Repository: {}", repo);
                            println!("Requested Skill: {}", skill);
                            println!("Resolved Directory: {}", exact_dir);
                            println!("Target Agent: {}", eff_agent);
                            println!("Install Command: {}", install_cmd);
                            println!("License: UNSPECIFIED (verify upstream before executing)");
                            println!("\nDry run only. Re-run with --execute after reviewing the upstream source.");
                            Ok(())
                        }
                    } else {
                        let ledger_path = root_dir.join(".installed-skills.json");
                        let github_api_base = std::env::var("SKILL_ROUTER_GITHUB_API_BASE")
                            .unwrap_or_else(|_| "https://api.github.com".to_string());
                        let github_raw_base = std::env::var("SKILL_ROUTER_GITHUB_RAW_BASE")
                            .unwrap_or_else(|_| "https://raw.githubusercontent.com".to_string());
                        let tracker = InstalledTracker::with_config(
                            &root_dir,
                            &ledger_path,
                            &github_api_base,
                            &github_raw_base,
                            15,
                            cli.no_network,
                        );
                        let options = InstallOptions {
                            repo,
                            skill,
                            agent: eff_agent,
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
            let github_api_base = std::env::var("SKILL_ROUTER_GITHUB_API_BASE")
                .unwrap_or_else(|_| "https://api.github.com".to_string());
            let github_raw_base = std::env::var("SKILL_ROUTER_GITHUB_RAW_BASE")
                .unwrap_or_else(|_| "https://raw.githubusercontent.com".to_string());
            let tracker = InstalledTracker::with_config(
                &root_dir,
                &ledger_path,
                &github_api_base,
                &github_raw_base,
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
            if let Some(explicit_json) = import_json {
                if !explicit_json.is_file() {
                    return Err(format!(
                        "Import JSON file not found: {}",
                        explicit_json.display()
                    ));
                }
                imported_count = store
                    .import_json_index(&explicit_json)
                    .map_err(|e| e.to_string())?;
            } else {
                let default_json = cli.root.join("catalog").join("skillsdirectory-index.json");
                if default_json.is_file() {
                    imported_count = store
                        .import_json_index(&default_json)
                        .map_err(|e| e.to_string())?;
                }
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
            let eff_agent = agent.unwrap_or_else(|| cli.agent.clone());
            let opts = EnterpriseSearchOptions {
                db_path: db,
                model_dir: model_path,
                agent: eff_agent,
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
                    "=== SQLite Catalogue Search '{}' (mode: {}, candidates: {}, confidence: {} [{:.4}]) ===",
                    res.query,
                    res.mode_used,
                    res.candidates_evaluated,
                    res.confidence_band.as_str(),
                    res.top_confidence
                );
                if let Some(reason) = &res.fallback_reason {
                    println!("Fallback notice: {}", reason);
                }
                if res.abstained {
                    println!(
                        "No suitable skill found (abstained: {}).",
                        res.abstention_reason
                            .as_deref()
                            .unwrap_or("insufficient confidence")
                    );
                } else {
                    for r in &res.results {
                        println!(
                            "- {} (Score: {:.4}, Confidence: {:.4}, Trust: {})",
                            r.skill.name,
                            r.relevance_score,
                            r.confidence_score,
                            r.skill.security_status
                        );
                    }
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
            revision,
            license,
            dims,
            model_path,
        }) => (|| -> Result<(), String> {
            let dir = model_path.unwrap_or_else(|| ModelManager::default_model_dir(&cli.root));
            let manifest = ModelManifest {
                model_id,
                revision,
                license,
                sha256,
                dims,
                ..Default::default()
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
        Some(Commands::Inspect { skill_id, db }) => (|| -> Result<(), String> {
            let local_match = router
                .local_registry
                .get_all_skills()
                .into_iter()
                .find(|s| s.id == skill_id || s.name == skill_id);

            let tracker = InstalledTracker::new(&root_dir);
            let installed_match = tracker
                .list_skills()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|s| s.skill_id == skill_id || s.name == skill_id);

            let db_path = db.unwrap_or_else(|| router.default_db_path());
            let catalog_match = if db_path.is_file() {
                let store = SqliteCatalogueStore::open(&db_path).map_err(|e| e.to_string())?;
                store.get_by_id(&skill_id).map_err(|e| e.to_string())?
            } else {
                None
            };

            if local_match.is_none() && installed_match.is_none() && catalog_match.is_none() {
                return Err(format!(
                    "Skill '{}' not found in local registry, installed ledger, or SQLite catalogue.",
                    skill_id
                ));
            }

            let skill_dir = local_match
                .as_ref()
                .and_then(|s| {
                    s.path
                        .as_deref()
                        .and_then(|p| resolve_skill_dir_on_disk(&root_dir, p))
                        .or_else(|| {
                            s.skill_directory
                                .as_deref()
                                .and_then(|p| resolve_skill_dir_on_disk(&root_dir, p))
                        })
                })
                .or_else(|| {
                    installed_match
                        .as_ref()
                        .and_then(|i| resolve_skill_dir_on_disk(&root_dir, &i.installation_path))
                })
                .or_else(|| {
                    catalog_match.as_ref().and_then(|s| {
                        s.path
                            .as_deref()
                            .and_then(|p| resolve_skill_dir_on_disk(&root_dir, p))
                            .or_else(|| {
                                s.skill_directory
                                    .as_deref()
                                    .and_then(|p| resolve_skill_dir_on_disk(&root_dir, p))
                            })
                    })
                });

            let mut directory_sha256: Option<String> = None;
            let mut security_assessment: Option<SecurityAssessment> = None;

            if let Some(ref dir) = skill_dir {
                directory_sha256 = Some(compute_directory_sha256(dir).map_err(|e| e.to_string())?);
                let skill_md_candidate = dir.join("SKILL.md");
                if let Some(skill_md) =
                    validate_skill_md_within_root(&root_dir, &skill_md_candidate)
                {
                    let content = std::fs::read_to_string(&skill_md).map_err(|e| e.to_string())?;
                    let scan_meta = local_match
                        .clone()
                        .or_else(|| catalog_match.clone())
                        .unwrap_or_else(|| {
                            let inst = installed_match.as_ref().unwrap();
                            SkillMetadata {
                                id: inst.skill_id.clone(),
                                name: inst.name.clone(),
                                slug: inst.skill_id.clone(),
                                description: String::new(),
                                path: Some(inst.installation_path.clone()),
                                repository: Some(inst.source.clone()),
                                skill_directory: Some(inst.installation_path.clone()),
                                tags: Vec::new(),
                                license: inst.license.clone(),
                                verified: false,
                                supported_agents: Some(vec![inst.target_agent.clone()]),
                                stars: 0,
                                security_status: inst.trust_status.clone(),
                                registry: "installed".to_string(),
                                source: Some(inst.source.clone()),
                            }
                        });
                    security_assessment = Some(router.scanner.scan(&content, &scan_meta));
                }
            }

            #[derive(Serialize)]
            struct InspectOut {
                skill_id: String,
                found_in_local: bool,
                found_in_installed: bool,
                found_in_catalogue: bool,
                local: Option<SkillMetadata>,
                installed: Option<skill_lifecycle::InstalledSkill>,
                catalogue: Option<SkillMetadata>,
                skill_dir: Option<String>,
                directory_sha256: Option<String>,
                security_assessment: Option<SecurityAssessment>,
            }

            let out = InspectOut {
                skill_id: skill_id.clone(),
                found_in_local: local_match.is_some(),
                found_in_installed: installed_match.is_some(),
                found_in_catalogue: catalog_match.is_some(),
                local: local_match,
                installed: installed_match,
                catalogue: catalog_match,
                skill_dir: skill_dir.as_ref().map(|p| p.display().to_string()),
                directory_sha256,
                security_assessment,
            };

            if cli.json {
                print_json(&out)
            } else {
                println!(
                    "{}",
                    style.heading(&format!("=== Skill Inspection: {} ===", out.skill_id))
                );
                println!(
                    "Sources: local={}, installed={}, catalogue={}",
                    out.found_in_local, out.found_in_installed, out.found_in_catalogue
                );
                if let Some(ref dir) = out.skill_dir {
                    println!("Disk Path: {}", dir);
                }
                if let Some(ref sha) = out.directory_sha256 {
                    println!("Directory SHA-256: {}", sha);
                }
                if let Some(ref sec) = out.security_assessment {
                    let status_str = if sec.is_blocked {
                        style.err(sec.trust_status.as_str())
                    } else if sec.is_approved {
                        style.ok(sec.trust_status.as_str())
                    } else {
                        style.warn(sec.trust_status.as_str())
                    };
                    println!(
                        "Trust Scan: {} (findings: {})",
                        status_str,
                        sec.findings.len()
                    );
                }
                Ok(())
            }
        })(),
        Some(Commands::RemoveSkill {
            skill,
            yes,
            dry_run,
        }) => (|| -> Result<(), String> {
            let tracker = InstalledTracker::new(&root_dir);

            #[derive(Serialize)]
            struct RemoveSkillOut {
                status: String,
                skill_id: String,
                name: String,
                installation_path: String,
                removed_from_ledger: bool,
                removed_from_disk: bool,
            }

            if dry_run {
                let planned = tracker.plan_uninstall(&skill).map_err(|e| e.to_string())?;
                let out = RemoveSkillOut {
                    status: "DRY_RUN".to_string(),
                    skill_id: planned.skill_id,
                    name: planned.name,
                    installation_path: planned.installation_path,
                    removed_from_ledger: false,
                    removed_from_disk: false,
                };
                if cli.json {
                    return print_json(&out);
                } else {
                    println!("{}", style.heading("=== Skill Removal Plan (Dry Run) ==="));
                    println!("Skill ID: {}", out.skill_id);
                    println!("Installation Path: {}", out.installation_path);
                    println!("Re-run with --yes (-y) to remove from ledger and disk.");
                    return Ok(());
                }
            }

            let installed = tracker
                .list_skills()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|s| s.skill_id == skill || s.name == skill)
                .ok_or_else(|| {
                    format!(
                        "Installed skill '{}' not found in .installed-skills.json.",
                        skill
                    )
                })?;

            if !yes {
                if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
                    let stdin = std::io::stdin();
                    let mut reader = stdin.lock();
                    let mut stdout = std::io::stdout();
                    let confirmed = confirm_removal_with(
                        &installed.skill_id,
                        &installed.installation_path,
                        &mut reader,
                        &mut stdout,
                    )?;
                    if !confirmed {
                        return Err("Removal cancelled by user.".to_string());
                    }
                } else {
                    return Err(
                        "Non-interactive mode: pass --yes (-y) to confirm removal or --dry-run to preview."
                            .to_string(),
                    );
                }
            }

            let report = tracker
                .uninstall_skill(&installed.skill_id)
                .map_err(|e| e.to_string())?;

            let out = RemoveSkillOut {
                status: "REMOVED".to_string(),
                skill_id: report.removed_skill.skill_id,
                name: report.removed_skill.name,
                installation_path: report.removed_skill.installation_path,
                removed_from_ledger: report.removed_from_ledger,
                removed_from_disk: report.removed_from_disk,
            };
            if cli.json {
                print_json(&out)
            } else {
                println!(
                    "{} '{}' (ledger: {}, disk: {})",
                    style.ok("Removed"),
                    out.skill_id,
                    out.removed_from_ledger,
                    out.removed_from_disk
                );
                Ok(())
            }
        })(),
        Some(Commands::Recover {}) => (|| -> Result<(), String> {
            let tracker = InstalledTracker::new(&root_dir);
            let tx_path = tracker.tx_intent_path();
            let pending_tx_before = std::fs::symlink_metadata(&tx_path).is_ok();
            tracker.recover().map_err(|e| e.to_string())?;
            let pending_tx_after = std::fs::symlink_metadata(&tx_path).is_ok();

            #[derive(Serialize)]
            struct RecoverOut {
                pending_tx_before: bool,
                pending_tx_after: bool,
                recovered: bool,
                tx_intent_path: String,
            }

            let out = RecoverOut {
                pending_tx_before,
                pending_tx_after,
                recovered: pending_tx_before && !pending_tx_after,
                tx_intent_path: tx_path.display().to_string(),
            };
            if cli.json {
                print_json(&out)
            } else {
                println!(
                    "{}",
                    style.heading("=== Lifecycle Transaction Recovery ===")
                );
                println!("Journal Path: {}", out.tx_intent_path);
                println!(
                    "Pending TX Before: {}, After: {}, Recovered: {}",
                    out.pending_tx_before, out.pending_tx_after, out.recovered
                );
                Ok(())
            }
        })(),
        Some(Commands::Doctor {}) => {
            let mandatory_skill_present = root_dir
                .join("skills")
                .join("core")
                .join("sort-the-issue")
                .join("SKILL.md")
                .is_file();

            let db_path = router.default_db_path();
            let db_exists = db_path.is_file();
            let (db_stats, db_error) = if db_exists {
                match SqliteCatalogueStore::open(&db_path) {
                    Ok(store) => match store.stats() {
                        Ok(s) => (Some(s), None),
                        Err(e) => (None, Some(e.to_string())),
                    },
                    Err(e) => (None, Some(e.to_string())),
                }
            } else {
                (None, None)
            };

            let tracker = InstalledTracker::new(&root_dir);
            let pending_tx_present = std::fs::symlink_metadata(tracker.tx_intent_path()).is_ok();
            let (verification_report, lifecycle_error) =
                if !tracker.ledger_path().exists() && !pending_tx_present {
                    (
                        Some(skill_lifecycle::VerificationReport {
                            total: 0,
                            intact: 0,
                            modified: 0,
                            missing: 0,
                            details: Vec::new(),
                        }),
                        None,
                    )
                } else {
                    match tracker.verify_skills() {
                        Ok(r) => (Some(r), None),
                        Err(e) => (None, Some(e.to_string())),
                    }
                };

            let model_dir = ModelManager::default_model_dir(&root_dir);
            let (model_verified, model_error) = match ModelManager::verify_model(&model_dir) {
                Ok(_) => (true, None),
                Err(e) => (false, Some(e.to_string())),
            };
            let ort_dylib_path = std::env::var("ORT_DYLIB_PATH").ok();

            #[derive(Serialize)]
            struct DoctorOut {
                root_dir: String,
                mandatory_skill_present: bool,
                sqlite_db_path: String,
                sqlite_db_exists: bool,
                sqlite_stats: Option<skill_registry::CatalogStats>,
                sqlite_error: Option<String>,
                pending_tx_present: bool,
                lifecycle_verification: Option<skill_lifecycle::VerificationReport>,
                lifecycle_error: Option<String>,
                onnx_feature_compiled: bool,
                ort_dylib_path_set: bool,
                ort_dylib_path: Option<String>,
                model_dir: String,
                model_verified: bool,
                model_error: Option<String>,
            }

            let out = DoctorOut {
                root_dir: root_dir.display().to_string(),
                mandatory_skill_present,
                sqlite_db_path: db_path.display().to_string(),
                sqlite_db_exists: db_exists,
                sqlite_stats: db_stats,
                sqlite_error: db_error,
                pending_tx_present,
                lifecycle_verification: verification_report,
                lifecycle_error,
                onnx_feature_compiled: cfg!(feature = "onnx"),
                ort_dylib_path_set: ort_dylib_path.is_some(),
                ort_dylib_path,
                model_dir: model_dir.display().to_string(),
                model_verified,
                model_error,
            };

            if cli.json {
                print_json(&out)
            } else {
                println!("{}", style.heading("=== Skill Router Diagnostics ==="));
                println!("Root Dir: {}", out.root_dir);
                println!(
                    "Mandatory Triage Skill: {}",
                    if out.mandatory_skill_present {
                        style.ok("OK")
                    } else {
                        style.err("MISSING")
                    }
                );
                println!(
                    "SQLite Catalogue ({}): {}",
                    out.sqlite_db_path,
                    if let Some(ref st) = out.sqlite_stats {
                        style.ok(&format!(
                            "OK ({} skills, {} FTS5, {} embedded)",
                            st.total_skills, st.fts_indexed_skills, st.embedded_skills
                        ))
                    } else if let Some(ref e) = out.sqlite_error {
                        style.err(&format!("ERROR: {}", e))
                    } else {
                        style.warn("NOT INITIALIZED")
                    }
                );
                println!(
                    "Lifecycle Pending TX: {}",
                    if out.pending_tx_present {
                        style.warn("PRESENT (run `skill-router recover`)")
                    } else {
                        style.ok("NONE")
                    }
                );
                println!(
                    "ONNX Feature: {}, ORT_DYLIB_PATH set: {}, Model Verified: {}",
                    out.onnx_feature_compiled, out.ort_dylib_path_set, out.model_verified
                );
                Ok(())
            }
        }
        Some(Commands::Config { action }) => {
            let overrides = CliConfigOverrides {
                workflow: if cli.workflow != "auto" {
                    Some(cli.workflow.clone())
                } else {
                    None
                },
                agent: if cli.agent != "antigravity" {
                    Some(cli.agent.clone())
                } else {
                    None
                },
                no_network: if cli.no_network { Some(true) } else { None },
            };
            match SkillRouterConfig::load_with_precedence(
                &root_dir,
                cli.config.as_deref(),
                &overrides,
            ) {
                Ok((cfg, loaded_path)) => match action {
                    ConfigAction::Validate {} => {
                        let out = serde_json::json!({
                            "valid": true,
                            "config_path": loaded_path.map(|p| p.display().to_string()),
                            "version": cfg.version,
                        });
                        if cli.json {
                            print_json(&out)
                        } else {
                            println!("Configuration valid (version {}).", cfg.version);
                            Ok(())
                        }
                    }
                    ConfigAction::Show {} => {
                        if cli.json {
                            print_json(&cfg)
                        } else {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&cfg)
                                    .unwrap_or_else(|_| "{}".to_string())
                            );
                            Ok(())
                        }
                    }
                },
                Err(e) => Err(e.to_string()),
            }
        }
        Some(Commands::Launch {
            executable,
            authorize,
            working_dir,
            timeout_ms,
            args,
        }) => {
            let overrides = CliConfigOverrides::default();
            match SkillRouterConfig::load_with_precedence(
                &root_dir,
                cli.config.as_deref(),
                &overrides,
            )
            .and_then(|(cfg, _)| {
                execute_external_bundle(
                    &cfg.launch,
                    &LaunchRequest {
                        executable,
                        args,
                        working_dir,
                        env: std::collections::HashMap::new(),
                        timeout_ms,
                        authorized: authorize,
                    },
                )
            }) {
                Ok(res) => {
                    let exit_code = res.exit_code;
                    let out_res = if cli.json {
                        print_json(&res)
                    } else {
                        if !res.stdout.is_empty() {
                            print!("{}", res.stdout);
                        }
                        if !res.stderr.is_empty() {
                            eprint!("{}", res.stderr);
                        }
                        Ok(())
                    };
                    if exit_code != 0 && out_res.is_ok() {
                        process::exit(exit_code);
                    }
                    out_res
                }
                Err(e) => Err(e.to_string()),
            }
        }
        None => {
            if cli.task_words.is_empty() {
                use clap::CommandFactory;
                let _ = Cli::command().print_help();
                eprintln!();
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
                        println!("=== AUTOMATIC SKILL ROUTER ===");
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
        if cli.json {
            eprintln!("{}", serde_json::json!({ "error": e }));
        } else {
            eprintln!("Error: {}", e);
        }
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_interactive_confirmation_accepts_y_and_rejects_n_or_empty() {
        let mut out = Vec::new();
        let mut yes_in = Cursor::new(b"y\n");
        assert!(confirm_removal_with("s1", ".agents/skills/s1", &mut yes_in, &mut out).unwrap());

        let mut yes_full = Cursor::new(b"YES\n");
        assert!(confirm_removal_with("s1", ".agents/skills/s1", &mut yes_full, &mut out).unwrap());

        let mut no_in = Cursor::new(b"n\n");
        assert!(!confirm_removal_with("s1", ".agents/skills/s1", &mut no_in, &mut out).unwrap());

        let mut empty_in = Cursor::new(b"\n");
        assert!(!confirm_removal_with("s1", ".agents/skills/s1", &mut empty_in, &mut out).unwrap());
    }

    #[test]
    fn test_resolve_skill_dir_on_disk_rejects_external_and_traversal_paths() {
        let root = std::env::temp_dir().join(format!("cli_path_guard_{}", uuid::Uuid::new_v4()));
        let inside = root.join("skills/community/demo");
        let outside = root
            .parent()
            .unwrap()
            .join(format!("outside_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(inside.join("SKILL.md"), "# Demo\n").unwrap();
        std::fs::write(outside.join("SKILL.md"), "# Outside\n").unwrap();

        assert!(resolve_skill_dir_on_disk(&root, "skills/community/demo").is_some());
        assert!(resolve_skill_dir_on_disk(&root, outside.to_str().unwrap()).is_none());
        assert!(resolve_skill_dir_on_disk(&root, "../outside").is_none());
        assert!(resolve_skill_dir_on_disk(&root, "skills/../../outside").is_none());
        assert!(resolve_skill_dir_on_disk(&root, "skills/\0bad").is_none());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn test_term_style_plain_vs_colored() {
        let plain = TermStyle { color: false };
        assert_eq!(plain.ok("OK"), "OK");
        assert_eq!(plain.heading("H"), "H");

        let colored = TermStyle { color: true };
        assert!(colored.ok("OK").contains("\x1b[1;32m"));
        assert!(colored.heading("H").contains("\x1b[1;36m"));
    }
}
