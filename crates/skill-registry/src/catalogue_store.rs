use crate::SkillMetadata;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CatalogStoreError {
    #[error("Storage IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Database corrupted: {0}")]
    Corrupted(String),
    #[error("Unsupported schema version {found}; expected <= {expected}")]
    UnsupportedSchemaVersion { found: u32, expected: u32 },
    #[error("Invalid skill metadata: {0}")]
    InvalidMetadata(String),
    #[error("Skill already exists: {0}")]
    AlreadyExists(String),
    #[error("Skill not found: {0}")]
    NotFound(String),
    #[error("Database error: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CatalogFilter {
    pub registry: Option<String>,
    pub security_status: Option<String>,
    pub tag: Option<String>,
    pub verified_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogStats {
    pub schema_version: u32,
    pub total_skills: usize,
    pub total_repositories: usize,
    pub total_tags: usize,
    pub embedded_skills: usize,
    pub fts_indexed_skills: usize,
    pub db_size_bytes: u64,
    pub index_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSyncCheckpoint {
    pub source: String,
    pub next_offset: usize,
    pub total_reported: Option<usize>,
    pub complete: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<SkillMetadata>,
    pub total_matching: usize,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Debug, Clone)]
pub struct StoredEmbedding {
    pub skill_id: String,
    pub model_id: String,
    pub dims: usize,
    pub vector: Vec<f32>,
    pub content_sha256: String,
}

/// Persistent catalogue storage abstraction decoupling application logic from SQLite.
pub trait CatalogueStore: Send + Sync {
    fn schema_version(&self) -> Result<u32, CatalogStoreError>;
    fn insert(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError>;
    fn update(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError>;
    fn delete(&mut self, id: &str) -> Result<bool, CatalogStoreError>;
    fn upsert(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError>;
    fn upsert_batch(&mut self, skills: &[SkillMetadata]) -> Result<usize, CatalogStoreError>;
    fn get_by_id(&self, id: &str) -> Result<Option<SkillMetadata>, CatalogStoreError>;
    fn search(
        &self,
        query: &str,
        filter: &CatalogFilter,
        limit: usize,
    ) -> Result<Vec<SkillMetadata>, CatalogStoreError>;
    fn list_paginated(
        &self,
        offset: usize,
        limit: usize,
        filter: &CatalogFilter,
    ) -> Result<CatalogPage, CatalogStoreError>;
    fn stats(&self) -> Result<CatalogStats, CatalogStoreError>;
    fn save_sync_checkpoint(
        &mut self,
        checkpoint: &CatalogSyncCheckpoint,
    ) -> Result<(), CatalogStoreError>;
    fn load_sync_checkpoint(
        &self,
        source: &str,
    ) -> Result<Option<CatalogSyncCheckpoint>, CatalogStoreError>;
}

/// Index lifecycle interface for building, incrementally updating, and rebuilding search indexes.
pub trait IndexBuilder: Send + Sync {
    fn build_full_index(&mut self) -> Result<usize, CatalogStoreError>;
    fn update_records(&mut self, skills: &[SkillMetadata]) -> Result<usize, CatalogStoreError>;
    fn remove_records(&mut self, ids: &[String]) -> Result<usize, CatalogStoreError>;
    fn rebuild_corrupted_index(&mut self) -> Result<usize, CatalogStoreError>;
}

pub fn validate_skill_id(id: &str) -> Result<(), CatalogStoreError> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err(CatalogStoreError::InvalidMetadata(
            "Skill id must be 1..=256 characters".to_string(),
        ));
    }
    if trimmed.contains('\0') || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(CatalogStoreError::InvalidMetadata(format!(
            "Skill id '{}' contains forbidden characters",
            id
        )));
    }
    Ok(())
}
