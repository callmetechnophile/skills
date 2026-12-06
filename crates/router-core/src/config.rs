use crate::RouterError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RuntimeConfig {
    #[serde(default = "default_preferred_runtime")]
    pub preferred: String,
    #[serde(default = "default_runtime_fallback")]
    pub fallback: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            preferred: default_preferred_runtime(),
            fallback: default_runtime_fallback(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EngineConfig {
    #[serde(default = "default_retrieval")]
    pub retrieval: String,
    #[serde(default = "default_neural")]
    pub neural: String,
    #[serde(default)]
    pub offline: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            retrieval: default_retrieval(),
            neural: default_neural(),
            offline: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CatalogueConfig {
    #[serde(default = "default_catalogue_path")]
    pub path: String,
    #[serde(default = "default_catalogue_db")]
    pub database: String,
    #[serde(
        rename = "registryUrl",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub registry_url: Option<String>,
    #[serde(
        rename = "githubApiBase",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub github_api_base: Option<String>,
    #[serde(
        rename = "githubRawBase",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub github_raw_base: Option<String>,
}

impl Default for CatalogueConfig {
    fn default() -> Self {
        Self {
            path: default_catalogue_path(),
            database: default_catalogue_db(),
            registry_url: None,
            github_api_base: None,
            github_raw_base: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SkillsConfig {
    #[serde(default = "default_skills_dir")]
    pub directory: String,
    #[serde(rename = "installedDirectory", default = "default_installed_dir")]
    pub installed_directory: String,
    #[serde(
        rename = "modelDirectory",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_directory: Option<String>,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            directory: default_skills_dir(),
            installed_directory: default_installed_dir(),
            model_directory: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SecurityConfig {
    #[serde(rename = "failClosed", default = "default_true")]
    pub fail_closed: bool,
    #[serde(rename = "requireTrustApproval", default = "default_true")]
    pub require_trust_approval: bool,
    #[serde(rename = "strictCompatibility", default = "default_true")]
    pub strict_compatibility: bool,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            fail_closed: true,
            require_trust_approval: true,
            strict_compatibility: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExecutionConfig {
    #[serde(default = "default_workflow")]
    pub workflow: String,
    #[serde(default = "default_agent")]
    pub agent: String,
    #[serde(rename = "maxParallelTasks", default = "default_max_parallel")]
    pub max_parallel_tasks: usize,
}

impl Default for ExecutionConfig {
    fn default() -> Self {
        Self {
            workflow: default_workflow(),
            agent: default_agent(),
            max_parallel_tasks: default_max_parallel(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LaunchConfig {
    #[serde(rename = "allowExternalExecution", default)]
    pub allow_external_execution: bool,
    #[serde(rename = "defaultTimeoutMs", default = "default_timeout_ms")]
    pub default_timeout_ms: u64,
    #[serde(rename = "allowedExecutables", default)]
    pub allowed_executables: Vec<String>,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        Self {
            allow_external_execution: false,
            default_timeout_ms: default_timeout_ms(),
            allowed_executables: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SkillRouterConfig {
    pub version: u32,
    #[serde(default)]
    pub runtime: RuntimeConfig,
    #[serde(default)]
    pub engine: EngineConfig,
    #[serde(default)]
    pub catalogue: CatalogueConfig,
    #[serde(default)]
    pub skills: SkillsConfig,
    #[serde(default)]
    pub security: SecurityConfig,
    #[serde(default)]
    pub execution: ExecutionConfig,
    #[serde(default)]
    pub launch: LaunchConfig,
}

impl Default for SkillRouterConfig {
    fn default() -> Self {
        Self {
            version: 1,
            runtime: RuntimeConfig::default(),
            engine: EngineConfig::default(),
            catalogue: CatalogueConfig::default(),
            skills: SkillsConfig::default(),
            security: SecurityConfig::default(),
            execution: ExecutionConfig::default(),
            launch: LaunchConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CliConfigOverrides {
    pub workflow: Option<String>,
    pub agent: Option<String>,
    pub no_network: Option<bool>,
}

impl SkillRouterConfig {
    pub fn validate(&self) -> Result<(), RouterError> {
        if self.version != 1 {
            return Err(RouterError::Custom(format!(
                "Unsupported config version '{}'; expected 1.",
                self.version
            )));
        }
        if !matches!(self.runtime.preferred.as_str(), "auto" | "rust" | "node") {
            return Err(RouterError::Custom(format!(
                "Invalid runtime.preferred '{}'; expected auto|rust|node.",
                self.runtime.preferred
            )));
        }
        if !matches!(self.runtime.fallback.as_str(), "error" | "none") {
            return Err(RouterError::Custom(format!(
                "Invalid runtime.fallback '{}'; expected error|none.",
                self.runtime.fallback
            )));
        }
        if !matches!(self.engine.retrieval.as_str(), "hybrid" | "bm25" | "ngram") {
            return Err(RouterError::Custom(format!(
                "Invalid engine.retrieval '{}'; expected hybrid|bm25|ngram.",
                self.engine.retrieval
            )));
        }
        if !matches!(
            self.engine.neural.as_str(),
            "optional" | "required" | "disabled"
        ) {
            return Err(RouterError::Custom(format!(
                "Invalid engine.neural '{}'; expected optional|required|disabled.",
                self.engine.neural
            )));
        }
        if !matches!(
            self.execution.workflow.as_str(),
            "auto" | "single" | "multi"
        ) {
            return Err(RouterError::Custom(format!(
                "Invalid execution.workflow '{}'; expected auto|single|multi.",
                self.execution.workflow
            )));
        }
        if self.execution.agent.trim().is_empty() {
            return Err(RouterError::Custom(
                "Invalid execution.agent: cannot be empty.".to_string(),
            ));
        }
        if self.execution.max_parallel_tasks == 0 || self.execution.max_parallel_tasks > 64 {
            return Err(RouterError::Custom(format!(
                "Invalid execution.maxParallelTasks '{}'; expected 1..=64.",
                self.execution.max_parallel_tasks
            )));
        }
        if self.launch.default_timeout_ms < 100 || self.launch.default_timeout_ms > 600_000 {
            return Err(RouterError::Custom(format!(
                "Invalid launch.defaultTimeoutMs '{}'; expected 100..=600000.",
                self.launch.default_timeout_ms
            )));
        }
        Ok(())
    }

    pub fn from_json_str(raw: &str) -> Result<Self, RouterError> {
        let cfg: Self = serde_json::from_str(raw)
            .map_err(|e| RouterError::Custom(format!("Invalid skill-router.config.json: {}", e)))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Loads config with precedence: CLI > environment > config file > defaults.
    pub fn load_with_precedence(
        root_dir: &Path,
        explicit_config: Option<&Path>,
        cli_overrides: &CliConfigOverrides,
    ) -> Result<(Self, Option<PathBuf>), RouterError> {
        let candidate_path = match explicit_config {
            Some(p) => {
                if !p.is_file() {
                    return Err(RouterError::Custom(format!(
                        "Config file not found: {}",
                        p.display()
                    )));
                }
                Some(p.to_path_buf())
            }
            None => {
                let default_path = root_dir.join("skill-router.config.json");
                if default_path.is_file() {
                    Some(default_path)
                } else {
                    None
                }
            }
        };

        let mut cfg = if let Some(ref p) = candidate_path {
            let raw = std::fs::read_to_string(p)?;
            Self::from_json_str(&raw)?
        } else {
            Self::default()
        };

        if let Ok(v) = std::env::var("SKILL_ROUTER_MODEL_DIR") {
            if !v.trim().is_empty() {
                cfg.skills.model_directory = Some(v);
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_REGISTRY_URL") {
            if !v.trim().is_empty() {
                cfg.catalogue.registry_url = Some(v);
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_GITHUB_API_BASE") {
            if !v.trim().is_empty() {
                cfg.catalogue.github_api_base = Some(v);
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_GITHUB_RAW_BASE") {
            if !v.trim().is_empty() {
                cfg.catalogue.github_raw_base = Some(v);
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_OFFLINE") {
            if matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes") {
                cfg.engine.offline = true;
            } else if matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no") {
                cfg.engine.offline = false;
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_AGENT") {
            if !v.trim().is_empty() {
                cfg.execution.agent = v;
            }
        }
        if let Ok(v) = std::env::var("SKILL_ROUTER_WORKFLOW") {
            if !v.trim().is_empty() {
                cfg.execution.workflow = v;
            }
        }

        if let Some(ref wf) = cli_overrides.workflow {
            cfg.execution.workflow = wf.clone();
        }
        if let Some(ref agent) = cli_overrides.agent {
            cfg.execution.agent = agent.clone();
        }
        if let Some(off) = cli_overrides.no_network {
            if off {
                cfg.engine.offline = true;
            }
        }

        cfg.validate()?;
        Ok((cfg, candidate_path))
    }
}

fn default_preferred_runtime() -> String {
    "auto".to_string()
}
fn default_runtime_fallback() -> String {
    "error".to_string()
}
fn default_retrieval() -> String {
    "hybrid".to_string()
}
fn default_neural() -> String {
    "optional".to_string()
}
fn default_catalogue_path() -> String {
    "./catalog".to_string()
}
fn default_catalogue_db() -> String {
    "./catalog/skills.db".to_string()
}
fn default_skills_dir() -> String {
    "./skills".to_string()
}
fn default_installed_dir() -> String {
    "./.agents/skills".to_string()
}
fn default_true() -> bool {
    true
}
fn default_workflow() -> String {
    "auto".to_string()
}
fn default_agent() -> String {
    "antigravity".to_string()
}
fn default_max_parallel() -> usize {
    4
}
fn default_timeout_ms() -> u64 {
    30_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_rejects_unknown_fields_and_invalid_values() {
        assert!(SkillRouterConfig::from_json_str(r#"{"version":1,"unknownKey":true}"#).is_err());
        assert!(SkillRouterConfig::from_json_str(r#"{"version":2}"#).is_err());
        assert!(SkillRouterConfig::from_json_str(
            r#"{"version":1,"runtime":{"preferred":"python"}}"#
        )
        .is_err());
        assert!(SkillRouterConfig::from_json_str(
            r#"{"version":1,"execution":{"maxParallelTasks":0}}"#
        )
        .is_err());
    }

    #[test]
    fn test_config_file_and_cli_precedence() {
        let temp_dir = std::env::temp_dir().join(format!("sr-cfg-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let cfg_path = temp_dir.join("skill-router.config.json");
        std::fs::write(
            &cfg_path,
            r#"{"version":1,"execution":{"workflow":"single","agent":"codex"}}"#,
        )
        .unwrap();

        let (cfg, loaded_path) = SkillRouterConfig::load_with_precedence(
            &temp_dir,
            Some(&cfg_path),
            &CliConfigOverrides {
                workflow: Some("multi".to_string()),
                agent: None,
                no_network: Some(true),
            },
        )
        .unwrap();
        assert_eq!(loaded_path.as_deref(), Some(cfg_path.as_path()));
        assert_eq!(cfg.execution.workflow, "multi");
        assert_eq!(cfg.execution.agent, "codex");
        assert!(cfg.engine.offline);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
