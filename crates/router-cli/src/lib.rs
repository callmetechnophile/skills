//! Public Rust library facade for `skill-router`.
//!
//! This crate exposes the stable high-level routing, configuration, security,
//! ranking, lifecycle, and safe external execution APIs without leaking internal
//! workspace crate structure.

pub use issue_analyzer::IssueAnalysis;
pub use router_core::{
    config::{CliConfigOverrides, LaunchConfig, SkillRouterConfig},
    launcher::{execute_external_bundle, LaunchRequest, LaunchResult},
    RouteOptions, RouteResult, RouterError, RoutingDecision, SkillRouter,
};
pub use skill_lifecycle::InstalledTracker;
pub use skill_ranking::{ConfidenceBand, RetrievalMode, RetrievalResponse};
pub use skill_registry::SkillMetadata;
pub use skill_security::{SecurityAssessment, TrustPolicy, TrustScanner, TrustStatus};
