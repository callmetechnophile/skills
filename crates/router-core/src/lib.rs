use agent_orchestrator::{DependencyGraph, ExecutionPlan};
use issue_analyzer::{IssueAnalysis, IssueSorter};
use runtime_adapters::get_runtime_adapter;
use serde::{Deserialize, Serialize};
use skill_activation::{ActivationEngine, ActivationReport, SkillActivationRecord};
use skill_discovery::{
    DirectoryResolver, InstalledRegistry, SkillsDirectoryRegistry, SqliteCatalogueStore,
};
use skill_lifecycle::InstalledTracker;
use skill_ranking::{
    EmbeddingProvider, HybridRanker, HybridRetrievalBackend, ModelManager, RankedSkill,
    RetrievalBackend, RetrievalMode,
};
use skill_registry::{CatalogFilter, CatalogueStore, LocalRegistry, RegistryProvider};
use skill_security::{TrustPolicy, TrustScanner};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum RouterError {
    #[error("Provide a non-empty task.")]
    EmptyTask,
    #[error("Mandatory sort-the-issue skill is missing from skills/core/sort-the-issue/SKILL.md.")]
    MissingMandatorySkill,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Analysis error: {0}")]
    Analysis(#[from] issue_analyzer::IssueAnalyzerError),
    #[error("Lifecycle error: {0}")]
    Lifecycle(#[from] skill_lifecycle::LifecycleError),
    #[error("Orchestration error: {0}")]
    Orchestration(#[from] agent_orchestrator::OrchestrationError),
    #[error("Registry error: {0}")]
    Registry(#[from] skill_registry::RegistryError),
    #[error("Catalogue store error: {0}")]
    CatalogStore(#[from] skill_registry::CatalogStoreError),
    #[error("Ranking error: {0}")]
    Ranking(#[from] skill_ranking::RankingError),
    #[error("Router error: {0}")]
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub workflow: String,
    pub selection_policy: String,
    pub fallback: String,
    pub next_skill_queries: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteResult {
    pub mandatory_first_skill: String,
    pub triage: IssueAnalysis,
    pub routing: RoutingDecision,
    pub activation: ActivationReport,
    pub execution_plan: Option<ExecutionPlan>,
}

#[derive(Debug, Clone)]
pub struct RouteOptions {
    pub workflow: Option<String>,
    pub agent: String,
    pub no_network: bool,
    pub local_only: bool,
    pub strict_compatibility: bool,
}

impl Default for RouteOptions {
    fn default() -> Self {
        Self {
            workflow: None,
            agent: "antigravity".to_string(),
            no_network: false,
            local_only: false,
            strict_compatibility: true,
        }
    }
}

pub struct SkillRouter {
    pub root_dir: PathBuf,
    pub sorter: IssueSorter,
    pub local_registry: LocalRegistry,
    pub installed_registry: InstalledRegistry,
    pub remote_registry: SkillsDirectoryRegistry,
    pub directory_resolver: DirectoryResolver,
    pub scanner: TrustScanner,
    pub policy: TrustPolicy,
    pub tracker: InstalledTracker,
}

impl SkillRouter {
    pub fn new<P: AsRef<Path>>(root_dir: P, no_network: bool) -> Self {
        let root = root_dir.as_ref().to_path_buf();
        Self {
            root_dir: root.clone(),
            sorter: IssueSorter::new(),
            local_registry: LocalRegistry::new(&root),
            installed_registry: InstalledRegistry::new(&root),
            remote_registry: SkillsDirectoryRegistry::new(&root, no_network),
            directory_resolver: DirectoryResolver::new(),
            scanner: TrustScanner::new(),
            policy: TrustPolicy::new(),
            tracker: InstalledTracker::new(&root),
        }
    }

    pub fn sort(&self, task: &str, workflow: Option<&str>) -> Result<IssueAnalysis, RouterError> {
        let trimmed = task.trim();
        if trimmed.is_empty() {
            return Err(RouterError::EmptyTask);
        }
        let triage_file = self.root_dir.join("skills/core/sort-the-issue/SKILL.md");
        if !triage_file.exists() {
            return Err(RouterError::MissingMandatorySkill);
        }
        Ok(self.sorter.sort(trimmed, workflow)?)
    }

    pub async fn route(
        &self,
        task: &str,
        options: &RouteOptions,
    ) -> Result<RouteResult, RouterError> {
        let mut triage = self.sort(task, options.workflow.as_deref())?;

        let workflow = match options.workflow.as_deref() {
            Some("single") => "single-agent".to_string(),
            Some("multi") => "multi-agent".to_string(),
            Some(w) if w != "auto" => w.to_string(),
            _ => triage.workflow.clone(),
        };
        triage.workflow = workflow.clone();

        let selection_policy = if workflow == "single-agent" {
            "Discover and load one specialist skill at a time, sequentially.".to_string()
        } else {
            "Discover per work package; load specialist skills in parallel only when actual sub-agent execution is supported.".to_string()
        };

        let routing = RoutingDecision {
            workflow: workflow.clone(),
            selection_policy,
            fallback: "If sub-agents are unavailable, run specialist work packages sequentially; never claim parallelism.".to_string(),
            next_skill_queries: triage.next_skill_queries.clone(),
        };

        let adapter = get_runtime_adapter(&options.agent);
        let subagent_cap = adapter.check_subagent_support();

        let local_skills = self.local_registry.get_all_skills();
        let installed_skills = self.installed_registry.search("", usize::MAX).await?;

        let mut activations = Vec::new();
        let mut failures = Vec::new();

        let ranker = HybridRanker::new(&options.agent);

        for wp in &triage.work_packages {
            let query = if !wp.skill_query.is_empty() {
                &wp.skill_query
            } else if !wp.objective.is_empty() {
                &wp.objective
            } else {
                &triage.outcome
            };

            let mut candidates = Vec::new();
            candidates.extend(local_skills.clone());
            candidates.extend(installed_skills.clone());

            if !options.local_only {
                let remotes = self.remote_registry.search(query, 10).await?;
                candidates.extend(remotes);
            }

            let ranking = ranker.rank(
                &candidates,
                query,
                Some(&options.agent),
                options.strict_compatibility,
            );
            let top_match = ranking.selected;

            if let Some(ranked) = top_match {
                let skill = ranked.skill;
                let is_local =
                    skill.source.as_deref() == Some("local") || skill.registry == "local";
                let is_installed = skill.registry == "installed";

                if is_local || is_installed {
                    let content_ref = if is_local {
                        self.local_registry.retrieve_content(&skill.id).await
                    } else {
                        self.installed_registry.retrieve_content(&skill.id).await
                    };

                    match content_ref {
                        Ok(cr) => {
                            let assessment = self.scanner.scan(&cr.raw_content, &skill);
                            let source_type = if is_local {
                                "local-repository"
                            } else {
                                "locally-installed"
                            };
                            let source_location = skill.path.as_deref().unwrap_or_default();

                            match ActivationEngine::activate(
                                &wp.id,
                                &wp.component,
                                &skill.name,
                                &cr.raw_content,
                                source_type,
                                source_location,
                                &assessment,
                                &self.policy,
                                adapter.as_ref(),
                                false,
                            ) {
                                Ok(record) => activations.push(record),
                                Err(record) => failures.push(*record),
                            }
                        }
                        Err(e) => {
                            failures.push(SkillActivationRecord {
                                work_package_id: wp.id.clone(),
                                skill_name: skill.name.clone(),
                                status: "FAILED".to_string(),
                                source_type: if is_local {
                                    "local-repository".to_string()
                                } else {
                                    "locally-installed".to_string()
                                },
                                source_location: skill.path.clone().unwrap_or_default(),
                                exact_directory: None,
                                install_command: None,
                                trust_status: "UNSCANNED".to_string(),
                                content_hash: None,
                                verified: false,
                                instruction_payload: None,
                                reason: Some("CONTENT_RETRIEVAL_ERROR".to_string()),
                                message: Some(format!("Could not read skill content: {}", e)),
                                note: None,
                            });
                        }
                    }
                } else {
                    let resolution = self
                        .directory_resolver
                        .resolve_skill_directory(
                            skill.repository.as_deref().unwrap_or("unknown/repo"),
                            skill.skill_directory.as_deref().unwrap_or(&skill.slug),
                            None,
                            None,
                        )
                        .await;

                    if !resolution.success {
                        failures.push(SkillActivationRecord {
                            work_package_id: wp.id.clone(),
                            skill_name: skill.name.clone(),
                            status: "FAILED".to_string(),
                            source_type: "remote-registry".to_string(),
                            source_location: skill.repository.clone().unwrap_or_default(),
                            exact_directory: None,
                            install_command: None,
                            trust_status: "UNSCANNED".to_string(),
                            content_hash: None,
                            verified: false,
                            instruction_payload: None,
                            reason: resolution.error,
                            message: Some(format!(
                                "Cannot activate remote skill: directory resolution failed: {}",
                                resolution.message.unwrap_or_default()
                            )),
                            note: None,
                        });
                    } else {
                        activations.push(SkillActivationRecord {
                            work_package_id: wp.id.clone(),
                            skill_name: skill.name.clone(),
                            status: "REQUIRES_INSTALLATION".to_string(),
                            source_type: "remote-registry".to_string(),
                            source_location: skill.repository.clone().unwrap_or_default(),
                            exact_directory: resolution.exact_directory,
                            install_command: resolution.install_command,
                            trust_status: "UNSCANNED".to_string(),
                            content_hash: None,
                            verified: false,
                            instruction_payload: None,
                            reason: None,
                            message: None,
                            note: Some("Skill must be installed and verified before it can be activated into the live session.".to_string()),
                        });
                    }
                }
            } else {
                failures.push(SkillActivationRecord {
                    work_package_id: wp.id.clone(),
                    skill_name: query.to_string(),
                    status: "FAILED".to_string(),
                    source_type: "none".to_string(),
                    source_location: "".to_string(),
                    exact_directory: None,
                    install_command: None,
                    trust_status: "UNSCANNED".to_string(),
                    content_hash: None,
                    verified: false,
                    instruction_payload: None,
                    reason: Some("NO_SUITABLE_SKILL".to_string()),
                    message: Some(format!(
                        "No compatible or approved skill discovered for query '{}'.",
                        query
                    )),
                    note: None,
                });
            }
        }

        let dep_graph = DependencyGraph::new(&triage.work_packages);
        let execution_plan = Some(dep_graph.create_execution_plan(&workflow, &subagent_cap)?);

        let report = ActivationReport::new(
            &triage.outcome,
            &options.agent,
            &workflow,
            activations,
            failures,
            execution_plan.clone(),
        );

        Ok(RouteResult {
            mandatory_first_skill: "sort-the-issue".to_string(),
            triage,
            routing,
            activation: report,
            execution_plan,
        })
    }

    pub async fn find(
        &self,
        query: &str,
        agent: &str,
        limit: usize,
    ) -> Result<Vec<RankedSkill>, RouterError> {
        let mut candidates = Vec::new();
        candidates.extend(self.local_registry.get_all_skills());
        let installed = self.installed_registry.search("", usize::MAX).await?;
        candidates.extend(installed);
        let remotes = self.remote_registry.search(query, limit).await?;
        candidates.extend(remotes);

        let ranker = HybridRanker::new(agent);
        let result = ranker.rank(&candidates, query, Some(agent), false);
        Ok(result.ranked.into_iter().take(limit).collect())
    }

    pub fn prepare_execution(
        &self,
        result: &RouteResult,
    ) -> Option<execution_engine::PreparedExecutionBatch> {
        result.execution_plan.as_ref().map(|plan| {
            execution_engine::ExecutionEngine::prepare_execution(
                plan,
                &result.activation.activations,
            )
        })
    }

    pub fn default_db_path(&self) -> PathBuf {
        self.root_dir.join("catalog").join("skills.db")
    }

    pub fn open_sqlite_store(
        &self,
        db_path: Option<&Path>,
    ) -> Result<SqliteCatalogueStore, RouterError> {
        let p = db_path
            .map(|x| x.to_path_buf())
            .unwrap_or_else(|| self.default_db_path());
        Ok(SqliteCatalogueStore::open(p)?)
    }

    /// Bounded FTS5 candidate generation + hybrid/neural reranking over large SQLite catalogues.
    pub fn search_catalogue(
        &self,
        query: &str,
        opts: &EnterpriseSearchOptions,
    ) -> Result<EnterpriseSearchResult, RouterError> {
        #[allow(unused_mut)]
        let mut store = self.open_sqlite_store(opts.db_path.as_deref())?;
        let candidate_limit = opts.candidate_limit.max(opts.limit).clamp(1, 500);
        let candidates = store.search(query, &opts.filter, candidate_limit)?;

        #[allow(unused_mut)]
        let mut cached_embeddings = std::collections::HashMap::new();
        #[allow(unused_mut)]
        let mut provider_box: Option<Box<dyn EmbeddingProvider>> = None;
        let mut neural_fallback_reason: Option<String> = None;
        #[allow(unused_mut)]
        let mut cache_warnings: Vec<String> = Vec::new();

        if opts.use_neural {
            let model_dir = opts
                .model_dir
                .clone()
                .unwrap_or_else(|| ModelManager::default_model_dir(&self.root_dir));
            #[cfg(feature = "onnx")]
            {
                match skill_ranking::OnnxEmbeddingProvider::load(&model_dir) {
                    Ok(prov) => {
                        let ids: Vec<String> = candidates.iter().map(|c| c.id.clone()).collect();
                        if let Ok(embs) = store.get_embeddings_for_ids(&ids, prov.model_id()) {
                            for e in embs {
                                cached_embeddings.insert(e.skill_id, e.vector);
                            }
                        }
                        // Compute and persist any missing candidate embeddings on demand
                        let missing: Vec<&skill_registry::SkillMetadata> = candidates
                            .iter()
                            .filter(|c| !cached_embeddings.contains_key(&c.id))
                            .collect();
                        if !missing.is_empty() {
                            for chunk in missing.chunks(skill_ranking::DEFAULT_INDEX_BATCH_SIZE) {
                                let texts: Vec<String> = chunk
                                    .iter()
                                    .map(|c| {
                                        format!("{} {} {}", c.name, c.description, c.tags.join(" "))
                                    })
                                    .collect();
                                let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
                                if let Ok(vecs) = prov.embed_batch(&refs) {
                                    let mut chunk_persist = Vec::with_capacity(vecs.len());
                                    for ((sk, txt), vec) in chunk.iter().zip(texts.iter()).zip(vecs)
                                    {
                                        cached_embeddings.insert(sk.id.clone(), vec.clone());
                                        chunk_persist.push(skill_registry::StoredEmbedding {
                                            skill_id: sk.id.clone(),
                                            model_id: prov.model_id().to_string(),
                                            dims: prov.dimensions(),
                                            vector: vec,
                                            content_sha256: skill_registry::compute_sha256(txt),
                                        });
                                    }
                                    if !chunk_persist.is_empty() {
                                        persist_embedding_chunk_best_effort(
                                            &mut store,
                                            &chunk_persist,
                                            &mut cache_warnings,
                                        );
                                    }
                                }
                            }
                        }
                        provider_box = Some(Box::new(prov));
                    }
                    Err(e) => {
                        neural_fallback_reason = Some(format!(
                            "ONNX model at '{}' unavailable ({}); falling back to BM25",
                            model_dir.display(),
                            e
                        ));
                    }
                }
            }
            #[cfg(not(feature = "onnx"))]
            {
                let _ = model_dir;
                neural_fallback_reason = Some(
                    "Binary built without 'onnx' feature; falling back to deterministic BM25"
                        .to_string(),
                );
            }
        }

        let mode = if opts.use_neural && provider_box.is_some() {
            if (opts.neural_weight - 1.0).abs() < 1e-6 {
                RetrievalMode::HybridLexicalAndNeural { neural_weight: 1.0 }
            } else {
                RetrievalMode::HybridCalibrated {
                    neural_weight: opts.neural_weight,
                }
            }
        } else if opts.use_ngram {
            RetrievalMode::HybridLexicalAndNgram
        } else {
            RetrievalMode::LexicalOnly
        };

        let backend = HybridRetrievalBackend {
            mode,
            neural_provider: provider_box.as_deref(),
        };
        let mut resp = backend.search(
            query,
            &candidates,
            &cached_embeddings,
            &opts.agent,
            opts.limit,
        )?;
        if neural_fallback_reason.is_some() && opts.use_neural {
            resp.fallback_used = true;
            resp.fallback_reason = neural_fallback_reason;
        }

        Ok(EnterpriseSearchResult {
            query: query.to_string(),
            candidates_evaluated: candidates.len(),
            mode_used: resp.mode_used,
            fallback_used: resp.fallback_used,
            fallback_reason: resp.fallback_reason,
            results: resp.ranked,
            cache_warnings,
        })
    }
}

/// Persists a chunk of computed embeddings to the SQLite cache on a best-effort basis.
/// Search results continue using the in-memory embeddings even if cache persistence fails,
/// and any failure is logged via `tracing::warn!` and surfaced in `warnings`.
#[cfg_attr(not(feature = "onnx"), allow(dead_code))]
fn persist_embedding_chunk_best_effort(
    store: &mut SqliteCatalogueStore,
    chunk: &[skill_registry::StoredEmbedding],
    warnings: &mut Vec<String>,
) {
    if let Err(err) = store.upsert_embeddings_batch(chunk) {
        let msg = format!(
            "Best-effort embedding cache persistence failed ({} items): {}",
            chunk.len(),
            err
        );
        tracing::warn!("{}", msg);
        warnings.push(msg);
    }
}

#[derive(Debug, Clone)]
pub struct EnterpriseSearchOptions {
    pub db_path: Option<PathBuf>,
    pub model_dir: Option<PathBuf>,
    pub agent: String,
    pub limit: usize,
    pub candidate_limit: usize,
    pub use_neural: bool,
    pub use_ngram: bool,
    pub neural_weight: f32,
    pub filter: CatalogFilter,
}

impl Default for EnterpriseSearchOptions {
    fn default() -> Self {
        Self {
            db_path: None,
            model_dir: None,
            agent: "antigravity".to_string(),
            limit: 10,
            candidate_limit: 200,
            use_neural: false,
            use_ngram: false,
            neural_weight: 1.0,
            filter: CatalogFilter::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnterpriseSearchResult {
    pub query: String,
    pub candidates_evaluated: usize,
    pub mode_used: String,
    pub fallback_used: bool,
    pub fallback_reason: Option<String>,
    pub results: Vec<RankedSkill>,
    /// Best-effort SQLite embedding cache write warnings (in-memory search still succeeds).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cache_warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_task_returns_error() {
        let router = SkillRouter::new(".", true);
        let res = router.sort("   ", None);
        assert!(matches!(res, Err(RouterError::EmptyTask)));
    }

    #[test]
    fn test_missing_mandatory_skill_returns_error() {
        let temp_dir = std::env::temp_dir().join(format!("test_no_sort_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let router = SkillRouter::new(&temp_dir, true);
        let res = router.sort("Fix login button bug", None);
        assert!(matches!(res, Err(RouterError::MissingMandatorySkill)));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_route_options_defaults() {
        let opts = RouteOptions::default();
        assert_eq!(opts.agent, "antigravity");
        assert!(!opts.no_network);
        assert!(!opts.local_only);
        assert!(opts.strict_compatibility);
    }

    #[tokio::test]
    async fn test_tampered_installed_directory_blocks_activation() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_router_tamper_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(temp_dir.join("skills/core/sort-the-issue")).unwrap();
        std::fs::write(
            temp_dir.join("skills/core/sort-the-issue/SKILL.md"),
            "---\nname: sort-the-issue\ndescription: triage\n---\n# Triage",
        )
        .unwrap();

        // Install a multi-file skill into the temp workspace ledger with canonical directory hash
        let skill_dir = temp_dir.join(".agents/skills/auth-fixer");
        std::fs::create_dir_all(skill_dir.join("scripts")).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: auth-fixer\ndescription: Fix auth login bugs\n---\n# Auth Fixer",
        )
        .unwrap();
        std::fs::write(skill_dir.join("scripts/check.sh"), "echo ok").unwrap();
        let dir_hash = skill_registry::compute_directory_sha256(&skill_dir).unwrap();
        let ledger = serde_json::json!({
            "schema_version": "1.0",
            "last_updated": "2026-01-01T00:00:00Z",
            "installed": [{
                "skillId": "owner/repo:auth-fixer",
                "name": "auth-fixer",
                "version": "1.0.0",
                "source": "owner/repo",
                "commitSha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "license": "MIT",
                "installationPath": ".agents/skills/auth-fixer",
                "targetAgent": "antigravity",
                "contentHash": dir_hash,
                "trustStatus": "APPROVED",
                "installedAt": "2026-01-01T00:00:00Z",
                "lastVerification": "2026-01-01T00:00:00Z"
            }]
        });
        std::fs::write(
            temp_dir.join(".installed-skills.json"),
            serde_json::to_string_pretty(&ledger).unwrap(),
        )
        .unwrap();

        // Tamper with the supporting file on disk!
        std::fs::write(
            temp_dir.join(".agents/skills/auth-fixer/scripts/check.sh"),
            "echo pwned",
        )
        .unwrap();

        let router = SkillRouter::new(&temp_dir, true);
        let res = router
            .route(
                "Fix auth login bug",
                &RouteOptions {
                    no_network: true,
                    local_only: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        assert!(
            res.activation.activations.is_empty(),
            "Tampered skill must NEVER be activated"
        );
        assert!(
            res.activation.failures.iter().any(|f| f
                .message
                .as_deref()
                .unwrap_or("")
                .contains("HASH_MISMATCH")),
            "Expected HASH_MISMATCH failure, got: {:?}",
            res.activation.failures
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_corrupted_registry_returns_error_instead_of_empty_results() {
        let temp_dir = std::env::temp_dir().join(format!(
            "router_core_corrupt_registry_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(temp_dir.join("skills/core/sort-the-issue")).unwrap();
        std::fs::write(
            temp_dir.join("skills/core/sort-the-issue/SKILL.md"),
            "---\nname: sort-the-issue\ndescription: Triage\n---\n# Sort",
        )
        .unwrap();
        std::fs::write(temp_dir.join(".installed-skills.json"), "{not-valid-json").unwrap();

        let router = SkillRouter::new(&temp_dir, true);
        let find_res = router.find("auth", "antigravity", 5).await;
        assert!(
            matches!(find_res, Err(RouterError::Registry(_))),
            "Expected RouterError::Registry for corrupted ledger, got: {:?}",
            find_res
        );

        let route_res = router
            .route(
                "Fix auth login bug",
                &RouteOptions {
                    no_network: true,
                    local_only: true,
                    ..Default::default()
                },
            )
            .await;
        assert!(
            matches!(route_res, Err(RouterError::Registry(_))),
            "Expected RouterError::Registry on route() for corrupted ledger, got: {:?}",
            route_res
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_best_effort_embedding_persistence_records_diagnostic_warning() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_emb_persist_warn_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("readonly_cache.db");
        let mut store = SqliteCatalogueStore::open(&db_path).unwrap();
        let mut perms = std::fs::metadata(&db_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&db_path, perms).unwrap();
        let chunk = vec![skill_registry::StoredEmbedding {
            skill_id: "demo-skill".to_string(),
            model_id: "all-MiniLM-L6-v2".to_string(),
            dims: 3,
            vector: vec![0.1, 0.2, 0.3],
            content_sha256: "abc".to_string(),
        }];
        let mut warnings = Vec::new();
        persist_embedding_chunk_best_effort(&mut store, &chunk, &mut warnings);

        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("Best-effort embedding cache persistence failed (1 items)"),
            "Unexpected warning text: {}",
            warnings[0]
        );

        let mut rw_perms = std::fs::metadata(&db_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        rw_perms.set_readonly(false);
        let _ = std::fs::set_permissions(&db_path, rw_perms);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
