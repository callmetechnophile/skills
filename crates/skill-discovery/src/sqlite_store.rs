use crate::SkillsDirectoryIndex;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use skill_registry::{
    validate_skill_id, CatalogFilter, CatalogPage, CatalogStats, CatalogStoreError,
    CatalogSyncCheckpoint, CatalogueStore, IndexBuilder, SkillMetadata, StoredEmbedding,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
const DEFAULT_BUSY_TIMEOUT_MS: u64 = 5000;

pub struct SqliteCatalogueStore {
    conn: Mutex<Connection>,
    db_path: Option<PathBuf>,
}

fn map_rusqlite_err(err: rusqlite::Error) -> CatalogStoreError {
    let msg = err.to_string();
    if let rusqlite::Error::SqliteFailure(code, _) = &err {
        if matches!(
            code.code,
            rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
        ) {
            return CatalogStoreError::Corrupted(msg);
        }
    }
    if msg.contains("malformed") || msg.contains("not a database") || msg.contains("corrupt") {
        CatalogStoreError::Corrupted(msg)
    } else {
        CatalogStoreError::Backend(msg)
    }
}

impl SqliteCatalogueStore {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, CatalogStoreError> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let is_new = !path_ref.exists();
        let conn = Connection::open(path_ref).map_err(map_rusqlite_err)?;

        #[cfg(unix)]
        if is_new {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path_ref, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(not(unix))]
        let _ = is_new;

        let mut store = Self {
            conn: Mutex::new(conn),
            db_path: Some(path_ref.to_path_buf()),
        };
        store.configure_and_migrate(true)?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, CatalogStoreError> {
        let conn = Connection::open_in_memory().map_err(map_rusqlite_err)?;
        let mut store = Self {
            conn: Mutex::new(conn),
            db_path: None,
        };
        store.configure_and_migrate(false)?;
        Ok(store)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, CatalogStoreError> {
        self.conn
            .lock()
            .map_err(|_| CatalogStoreError::Backend("SQLite connection mutex poisoned".to_string()))
    }

    fn configure_and_migrate(&mut self, file_backed: bool) -> Result<(), CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        conn.busy_timeout(Duration::from_millis(DEFAULT_BUSY_TIMEOUT_MS))
            .map_err(map_rusqlite_err)?;
        if file_backed {
            conn.pragma_update(None, "journal_mode", "WAL")
                .map_err(map_rusqlite_err)?;
        }
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(map_rusqlite_err)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(map_rusqlite_err)?;

        let _: i64 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
            .map_err(map_rusqlite_err)?;

        let has_meta: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='catalogue_metadata')",
                [],
                |r| r.get(0),
            )
            .map_err(map_rusqlite_err)?;

        if has_meta {
            let ver_str: Option<String> = conn
                .query_row(
                    "SELECT value FROM catalogue_metadata WHERE key = 'schema_version'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_rusqlite_err)?;
            if let Some(vs) = ver_str {
                let ver: u32 = vs.parse().map_err(|_| {
                    CatalogStoreError::Corrupted(format!("Invalid schema_version '{}'", vs))
                })?;
                if ver > CURRENT_SCHEMA_VERSION {
                    return Err(CatalogStoreError::UnsupportedSchemaVersion {
                        found: ver,
                        expected: CURRENT_SCHEMA_VERSION,
                    });
                }
            }
        }

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        tx.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS repositories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                url TEXT
            );

            CREATE TABLE IF NOT EXISTS skills (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                slug TEXT NOT NULL,
                description TEXT NOT NULL,
                path TEXT,
                repository_id INTEGER REFERENCES repositories(id) ON DELETE SET NULL,
                repository_raw TEXT,
                skill_directory TEXT,
                license TEXT NOT NULL,
                security_status TEXT NOT NULL,
                verified INTEGER NOT NULL DEFAULT 0,
                supported_agents_json TEXT,
                stars INTEGER NOT NULL DEFAULT 0,
                registry TEXT NOT NULL,
                source TEXT,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_skills_name ON skills(name);
            CREATE INDEX IF NOT EXISTS idx_skills_slug ON skills(slug);
            CREATE INDEX IF NOT EXISTS idx_skills_registry ON skills(registry);
            CREATE INDEX IF NOT EXISTS idx_skills_security_status ON skills(security_status);
            CREATE INDEX IF NOT EXISTS idx_skills_stars ON skills(stars DESC);

            CREATE TABLE IF NOT EXISTS skill_tags (
                skill_id TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
                tag TEXT NOT NULL,
                PRIMARY KEY (skill_id, tag)
            );
            CREATE INDEX IF NOT EXISTS idx_skill_tags_tag ON skill_tags(tag);

            CREATE TABLE IF NOT EXISTS catalogue_metadata (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sync_checkpoints (
                source TEXT PRIMARY KEY,
                next_offset INTEGER NOT NULL DEFAULT 0,
                total_reported INTEGER,
                complete INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS index_metadata (
                index_name TEXT PRIMARY KEY,
                schema_version INTEGER NOT NULL,
                doc_count INTEGER NOT NULL DEFAULT 0,
                last_rebuilt_at TEXT NOT NULL,
                status TEXT NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS skills_fts USING fts5(
                id UNINDEXED,
                name,
                description,
                tags,
                tokenize='porter unicode61'
            );

            CREATE TABLE IF NOT EXISTS skill_embeddings (
                skill_id TEXT PRIMARY KEY REFERENCES skills(id) ON DELETE CASCADE,
                model_id TEXT NOT NULL,
                dims INTEGER NOT NULL,
                vector_blob BLOB NOT NULL,
                content_sha256 TEXT NOT NULL
            );
            "#,
        )
        .map_err(map_rusqlite_err)?;

        let now = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO catalogue_metadata(key, value) VALUES('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![CURRENT_SCHEMA_VERSION.to_string()],
        )
        .map_err(map_rusqlite_err)?;

        tx.execute(
            "INSERT OR IGNORE INTO index_metadata(index_name, schema_version, doc_count, last_rebuilt_at, status)
             VALUES('skills_fts', ?1, 0, ?2, 'READY')",
            params![CURRENT_SCHEMA_VERSION, now],
        )
        .map_err(map_rusqlite_err)?;

        tx.commit().map_err(map_rusqlite_err)?;
        Ok(())
    }

    fn validate_skill(skill: &SkillMetadata) -> Result<(), CatalogStoreError> {
        validate_skill_id(&skill.id)?;
        if skill.name.trim().is_empty() {
            return Err(CatalogStoreError::InvalidMetadata(format!(
                "Skill '{}' has empty name",
                skill.id
            )));
        }
        if let Some(p) = &skill.path {
            if p.contains("..") || p.contains('\0') {
                return Err(CatalogStoreError::InvalidMetadata(format!(
                    "Skill '{}' path '{}' contains forbidden traversal",
                    skill.id, p
                )));
            }
        }
        Ok(())
    }

    fn resolve_or_insert_repo(
        tx: &Transaction<'_>,
        repo_name: Option<&str>,
        cache: &mut std::collections::HashMap<String, i64>,
    ) -> Result<Option<i64>, CatalogStoreError> {
        let Some(name) = repo_name.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        if let Some(&id) = cache.get(name) {
            return Ok(Some(id));
        }
        tx.prepare_cached("INSERT OR IGNORE INTO repositories(name, url) VALUES(?1, NULL)")
            .map_err(map_rusqlite_err)?
            .execute(params![name])
            .map_err(map_rusqlite_err)?;
        let id: i64 = tx
            .prepare_cached("SELECT id FROM repositories WHERE name = ?1")
            .map_err(map_rusqlite_err)?
            .query_row(params![name], |r| r.get(0))
            .map_err(map_rusqlite_err)?;
        cache.insert(name.to_string(), id);
        Ok(Some(id))
    }

    fn upsert_in_tx(
        tx: &Transaction<'_>,
        skill: &SkillMetadata,
        now: &str,
        repo_cache: &mut std::collections::HashMap<String, i64>,
    ) -> Result<(), CatalogStoreError> {
        Self::validate_skill(skill)?;
        let repo_id = Self::resolve_or_insert_repo(tx, skill.repository.as_deref(), repo_cache)?;
        let agents_json = skill
            .supported_agents
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let slug = if skill.slug.is_empty() {
            skill.id.to_lowercase()
        } else {
            skill.slug.clone()
        };

        let existing_rowid: Option<i64> = tx
            .prepare_cached("SELECT rowid FROM skills WHERE id = ?1")
            .map_err(map_rusqlite_err)?
            .query_row(params![skill.id], |r| r.get(0))
            .optional()
            .map_err(map_rusqlite_err)?;

        if let Some(rid) = existing_rowid {
            tx.prepare_cached("DELETE FROM skills_fts WHERE rowid = ?1")
                .map_err(map_rusqlite_err)?
                .execute(params![rid])
                .map_err(map_rusqlite_err)?;
            tx.prepare_cached("DELETE FROM skill_tags WHERE skill_id = ?1")
                .map_err(map_rusqlite_err)?
                .execute(params![skill.id])
                .map_err(map_rusqlite_err)?;
        }

        tx.prepare_cached(
            r#"
            INSERT INTO skills(
                id, name, slug, description, path, repository_id, repository_raw,
                skill_directory, license, security_status, verified,
                supported_agents_json, stars, registry, source, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                slug = excluded.slug,
                description = excluded.description,
                path = excluded.path,
                repository_id = excluded.repository_id,
                repository_raw = excluded.repository_raw,
                skill_directory = excluded.skill_directory,
                license = excluded.license,
                security_status = excluded.security_status,
                verified = excluded.verified,
                supported_agents_json = excluded.supported_agents_json,
                stars = excluded.stars,
                registry = excluded.registry,
                source = excluded.source,
                updated_at = excluded.updated_at
            "#,
        )
        .map_err(map_rusqlite_err)?
        .execute(params![
            skill.id,
            skill.name,
            slug,
            skill.description,
            skill.path,
            repo_id,
            skill.repository,
            skill.skill_directory,
            skill.license,
            skill.security_status,
            if skill.verified { 1i64 } else { 0i64 },
            agents_json,
            skill.stars as i64,
            skill.registry,
            skill.source,
            now
        ])
        .map_err(map_rusqlite_err)?;

        let rowid = existing_rowid.unwrap_or_else(|| tx.last_insert_rowid());

        let mut seen_tags = HashSet::new();
        let mut clean_tags = Vec::new();
        for tag in &skill.tags {
            let clean = tag.trim();
            if !clean.is_empty() && seen_tags.insert(clean.to_string()) {
                tx.prepare_cached("INSERT INTO skill_tags(skill_id, tag) VALUES(?1, ?2)")
                    .map_err(map_rusqlite_err)?
                    .execute(params![skill.id, clean])
                    .map_err(map_rusqlite_err)?;
                clean_tags.push(clean);
            }
        }

        let tags_joined = clean_tags.join(" ");
        tx.prepare_cached(
            "INSERT INTO skills_fts(rowid, id, name, description, tags) VALUES(?1, ?2, ?3, ?4, ?5)",
        )
        .map_err(map_rusqlite_err)?
        .execute(params![
            rowid,
            skill.id,
            skill.name,
            skill.description,
            tags_joined
        ])
        .map_err(map_rusqlite_err)?;

        Ok(())
    }

    fn load_tags_for_skill(
        conn: &Connection,
        skill_id: &str,
    ) -> Result<Vec<String>, CatalogStoreError> {
        let mut stmt = conn
            .prepare("SELECT tag FROM skill_tags WHERE skill_id = ?1 ORDER BY tag ASC")
            .map_err(map_rusqlite_err)?;
        let rows = stmt
            .query_map(params![skill_id], |r| r.get::<_, String>(0))
            .map_err(map_rusqlite_err)?;
        let mut tags = Vec::new();
        for row in rows {
            tags.push(row.map_err(map_rusqlite_err)?);
        }
        Ok(tags)
    }

    fn row_to_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<SkillMetadata> {
        let id: String = row.get(0)?;
        let supported_agents_json: Option<String> = row.get(9)?;
        let supported_agents = match supported_agents_json.as_deref() {
            None => None,
            Some(j) => match serde_json::from_str::<Vec<String>>(j) {
                Ok(v) => Some(v),
                Err(_) => Some(Vec::new()),
            },
        };
        let verified_i: i64 = row.get(8)?;
        let stars_i: i64 = row.get(10)?;
        Ok(SkillMetadata {
            id,
            name: row.get(1)?,
            slug: row.get(2)?,
            description: row.get(3)?,
            path: row.get(4)?,
            repository: row.get(5)?,
            skill_directory: row.get(6)?,
            license: row.get(7)?,
            security_status: row.get(11)?,
            verified: verified_i != 0,
            supported_agents,
            tags: vec![],
            stars: stars_i.max(0) as u64,
            registry: row.get(12)?,
            source: row.get(13)?,
        })
    }

    fn sanitize_fts_query(query: &str) -> String {
        let raw_tokens: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .filter(|t| !t.is_empty())
            .map(|t| t.replace('"', ""))
            .filter(|t| !t.is_empty())
            .collect();
        raw_tokens
            .into_iter()
            .filter(|t| t.chars().any(|c| c.is_alphanumeric()))
            .map(|t| format!("\"{}\"*", t))
            .collect::<Vec<String>>()
            .join(" OR ")
    }

    pub fn import_json_index<P: AsRef<Path>>(
        &mut self,
        index_path: P,
    ) -> Result<usize, CatalogStoreError> {
        let content = std::fs::read_to_string(index_path.as_ref())?;
        let index: SkillsDirectoryIndex = serde_json::from_str(&content)?;
        let count = self.upsert_batch(&index.skills)?;
        let checkpoint = CatalogSyncCheckpoint {
            source: index.source,
            next_offset: index.next_offset,
            total_reported: index.total,
            complete: index.complete,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.save_sync_checkpoint(&checkpoint)?;
        Ok(count)
    }

    pub fn export_json_index<P: AsRef<Path>>(
        &self,
        index_path: P,
        source: &str,
    ) -> Result<usize, CatalogStoreError> {
        let page = self.list_paginated(0, usize::MAX, &CatalogFilter::default())?;
        let checkpoint = self.load_sync_checkpoint(source)?;
        let index = SkillsDirectoryIndex {
            source: source.to_string(),
            fetched_at: Some(Utc::now().to_rfc3339()),
            total: Some(page.items.len()),
            next_offset: checkpoint.as_ref().map(|c| c.next_offset).unwrap_or(0),
            complete: checkpoint.as_ref().map(|c| c.complete).unwrap_or(true),
            skills: page.items,
        };
        let total = index.skills.len();
        let json = serde_json::to_string_pretty(&index)? + "\n";
        let path_ref = index_path.as_ref();
        if let Some(parent) = path_ref.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp_path = path_ref.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
        std::fs::write(&tmp_path, json.as_bytes())?;
        std::fs::rename(&tmp_path, path_ref)?;
        Ok(total)
    }

    pub fn upsert_embeddings_batch(
        &mut self,
        embeddings: &[StoredEmbedding],
    ) -> Result<usize, CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        for emb in embeddings {
            if emb.model_id.trim().is_empty() || emb.content_sha256.trim().is_empty() {
                return Err(CatalogStoreError::InvalidMetadata(format!(
                    "Empty model_id or content_sha256 for embedding '{}'",
                    emb.skill_id
                )));
            }
            if emb.dims == 0 || emb.dims != emb.vector.len() {
                return Err(CatalogStoreError::InvalidMetadata(format!(
                    "Embedding dimension mismatch for '{}': dims={}, len={}",
                    emb.skill_id,
                    emb.dims,
                    emb.vector.len()
                )));
            }
            let mut blob = Vec::with_capacity(emb.vector.len() * 4);
            for &v in &emb.vector {
                if !v.is_finite() {
                    return Err(CatalogStoreError::InvalidMetadata(format!(
                        "Non-finite embedding value for '{}'",
                        emb.skill_id
                    )));
                }
                blob.extend_from_slice(&v.to_le_bytes());
            }
            tx.execute(
                r#"
                INSERT INTO skill_embeddings(skill_id, model_id, dims, vector_blob, content_sha256)
                VALUES(?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(skill_id) DO UPDATE SET
                    model_id = excluded.model_id,
                    dims = excluded.dims,
                    vector_blob = excluded.vector_blob,
                    content_sha256 = excluded.content_sha256
                "#,
                params![
                    emb.skill_id,
                    emb.model_id,
                    emb.dims as i64,
                    blob,
                    emb.content_sha256
                ],
            )
            .map_err(map_rusqlite_err)?;
        }
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(embeddings.len())
    }

    pub fn get_embeddings_for_ids(
        &self,
        ids: &[String],
        model_id: &str,
    ) -> Result<Vec<StoredEmbedding>, CatalogStoreError> {
        let conn = self.lock_conn()?;
        let mut out = Vec::new();
        let mut stmt = conn
            .prepare(
                "SELECT skill_id, model_id, dims, vector_blob, content_sha256
                 FROM skill_embeddings WHERE skill_id = ?1 AND model_id = ?2",
            )
            .map_err(map_rusqlite_err)?;
        for id in ids {
            let row = stmt
                .query_row(params![id, model_id], |r| {
                    let skill_id: String = r.get(0)?;
                    let model_id: String = r.get(1)?;
                    let dims_i: i64 = r.get(2)?;
                    let blob: Vec<u8> = r.get(3)?;
                    let sha: String = r.get(4)?;
                    Ok((skill_id, model_id, dims_i, blob, sha))
                })
                .optional()
                .map_err(map_rusqlite_err)?;
            if let Some((skill_id, model_id, dims_i, blob, sha)) = row {
                if dims_i <= 0 || sha.trim().is_empty() {
                    continue;
                }
                let dims = dims_i as usize;
                if blob.len() == dims * 4 {
                    let vector: Vec<f32> = blob
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&c| f32::from_le_bytes(c))
                        .collect();
                    if vector.iter().all(|v| v.is_finite()) {
                        out.push(StoredEmbedding {
                            skill_id,
                            model_id,
                            dims,
                            vector,
                            content_sha256: sha,
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}

impl CatalogueStore for SqliteCatalogueStore {
    fn schema_version(&self) -> Result<u32, CatalogStoreError> {
        let conn = self.lock_conn()?;
        let val: String = conn
            .query_row(
                "SELECT value FROM catalogue_metadata WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .map_err(map_rusqlite_err)?;
        val.parse::<u32>()
            .map_err(|_| CatalogStoreError::Corrupted(format!("Invalid schema_version '{}'", val)))
    }

    fn insert(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError> {
        Self::validate_skill(skill)?;
        {
            let conn = self.lock_conn()?;
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM skills WHERE id = ?1)",
                    params![skill.id],
                    |r| r.get(0),
                )
                .map_err(map_rusqlite_err)?;
            if exists {
                return Err(CatalogStoreError::AlreadyExists(skill.id.clone()));
            }
        }
        self.upsert(skill)
    }

    fn update(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError> {
        Self::validate_skill(skill)?;
        {
            let conn = self.lock_conn()?;
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM skills WHERE id = ?1)",
                    params![skill.id],
                    |r| r.get(0),
                )
                .map_err(map_rusqlite_err)?;
            if !exists {
                return Err(CatalogStoreError::NotFound(skill.id.clone()));
            }
        }
        self.upsert(skill)
    }

    fn delete(&mut self, id: &str) -> Result<bool, CatalogStoreError> {
        validate_skill_id(id)?;
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        let rid: Option<i64> = tx
            .query_row("SELECT rowid FROM skills WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(map_rusqlite_err)?;
        if let Some(r) = rid {
            tx.execute("DELETE FROM skills_fts WHERE rowid = ?1", params![r])
                .map_err(map_rusqlite_err)?;
        }
        let deleted = tx
            .execute("DELETE FROM skills WHERE id = ?1", params![id])
            .map_err(map_rusqlite_err)?;
        if deleted > 0 {
            let total: i64 = tx
                .query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let now = Utc::now().to_rfc3339();
            tx.execute(
                "UPDATE index_metadata SET doc_count = ?1, last_rebuilt_at = ?2 WHERE index_name = 'skills_fts'",
                params![total, now],
            )
            .map_err(map_rusqlite_err)?;
        }
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(deleted > 0)
    }

    fn upsert(&mut self, skill: &SkillMetadata) -> Result<(), CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        let now = Utc::now().to_rfc3339();
        let mut repo_cache = std::collections::HashMap::new();
        Self::upsert_in_tx(&tx, skill, &now, &mut repo_cache)?;
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0))
            .map_err(map_rusqlite_err)?;
        tx.execute(
            "UPDATE index_metadata SET doc_count = ?1, last_rebuilt_at = ?2 WHERE index_name = 'skills_fts'",
            params![total, now],
        )
        .map_err(map_rusqlite_err)?;
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(())
    }

    fn upsert_batch(&mut self, skills: &[SkillMetadata]) -> Result<usize, CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        let now = Utc::now().to_rfc3339();
        let mut repo_cache = std::collections::HashMap::new();
        for skill in skills {
            Self::upsert_in_tx(&tx, skill, &now, &mut repo_cache)?;
        }
        tx.execute(
            "UPDATE index_metadata SET doc_count = (SELECT COUNT(*) FROM skills), last_rebuilt_at = ?1, status = 'READY' WHERE index_name = 'skills_fts'",
            params![now],
        )
        .map_err(map_rusqlite_err)?;
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(skills.len())
    }

    fn get_by_id(&self, id: &str) -> Result<Option<SkillMetadata>, CatalogStoreError> {
        validate_skill_id(id)?;
        let conn = self.lock_conn()?;
        let mut skill_opt = conn
            .query_row(
                r#"
                SELECT id, name, slug, description, path, repository_raw,
                       skill_directory, license, verified, supported_agents_json,
                       stars, security_status, registry, source
                FROM skills WHERE id = ?1
                "#,
                params![id],
                Self::row_to_skill,
            )
            .optional()
            .map_err(map_rusqlite_err)?;
        if let Some(ref mut s) = skill_opt {
            s.tags = Self::load_tags_for_skill(&conn, &s.id)?;
        }
        Ok(skill_opt)
    }

    fn search(
        &self,
        query: &str,
        filter: &CatalogFilter,
        limit: usize,
    ) -> Result<Vec<SkillMetadata>, CatalogStoreError> {
        let fts_query = Self::sanitize_fts_query(query);
        if fts_query.is_empty() {
            return Ok(self.list_paginated(0, limit, filter)?.items);
        }

        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                r#"
                SELECT s.id, s.name, s.slug, s.description, s.path, s.repository_raw,
                       s.skill_directory, s.license, s.verified, s.supported_agents_json,
                       s.stars, s.security_status, s.registry, s.source,
                       COALESCE((SELECT group_concat(tag, char(31)) FROM (SELECT st.tag AS tag FROM skill_tags st WHERE st.skill_id = s.id ORDER BY st.tag ASC)), '')
                FROM skills_fts f
                JOIN skills s ON s.id = f.id
                WHERE skills_fts MATCH ?1
                  AND (?2 IS NULL OR s.registry = ?2)
                  AND (?3 IS NULL OR s.security_status = ?3)
                  AND (?4 = 0 OR s.verified = 1)
                  AND (?5 IS NULL OR EXISTS (SELECT 1 FROM skill_tags st WHERE st.skill_id = s.id AND st.tag = ?5))
                ORDER BY bm25(skills_fts, 3.0, 1.0, 2.0) ASC, s.stars DESC, s.id ASC
                LIMIT ?6
                "#,
            )
            .map_err(map_rusqlite_err)?;

        let rows = stmt
            .query_map(
                params![
                    fts_query,
                    filter.registry,
                    filter.security_status,
                    if filter.verified_only { 1i64 } else { 0i64 },
                    filter.tag,
                    limit as i64
                ],
                |r| {
                    let mut s = Self::row_to_skill(r)?;
                    let tags_joined: String = r.get(14)?;
                    if !tags_joined.is_empty() {
                        s.tags = tags_joined.split('\x1f').map(|t| t.to_string()).collect();
                    }
                    Ok(s)
                },
            )
            .map_err(map_rusqlite_err)?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(map_rusqlite_err)?);
        }
        Ok(results)
    }

    fn list_paginated(
        &self,
        offset: usize,
        limit: usize,
        filter: &CatalogFilter,
    ) -> Result<CatalogPage, CatalogStoreError> {
        let conn = self.lock_conn()?;
        let total_matching: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*)
                FROM skills s
                WHERE (?1 IS NULL OR s.registry = ?1)
                  AND (?2 IS NULL OR s.security_status = ?2)
                  AND (?3 = 0 OR s.verified = 1)
                  AND (?4 IS NULL OR EXISTS (SELECT 1 FROM skill_tags st WHERE st.skill_id = s.id AND st.tag = ?4))
                "#,
                params![
                    filter.registry,
                    filter.security_status,
                    if filter.verified_only { 1i64 } else { 0i64 },
                    filter.tag
                ],
                |r| r.get(0),
            )
            .map_err(map_rusqlite_err)?;

        let eff_limit = if limit == usize::MAX {
            i64::MAX
        } else {
            limit as i64
        };
        let mut stmt = conn
            .prepare(
                r#"
                SELECT s.id, s.name, s.slug, s.description, s.path, s.repository_raw,
                       s.skill_directory, s.license, s.verified, s.supported_agents_json,
                       s.stars, s.security_status, s.registry, s.source,
                       COALESCE((SELECT group_concat(tag, char(31)) FROM (SELECT st.tag AS tag FROM skill_tags st WHERE st.skill_id = s.id ORDER BY st.tag ASC)), '')
                FROM skills s
                WHERE (?1 IS NULL OR s.registry = ?1)
                  AND (?2 IS NULL OR s.security_status = ?2)
                  AND (?3 = 0 OR s.verified = 1)
                  AND (?4 IS NULL OR EXISTS (SELECT 1 FROM skill_tags st WHERE st.skill_id = s.id AND st.tag = ?4))
                ORDER BY s.stars DESC, s.id ASC
                LIMIT ?5 OFFSET ?6
                "#,
            )
            .map_err(map_rusqlite_err)?;

        let rows = stmt
            .query_map(
                params![
                    filter.registry,
                    filter.security_status,
                    if filter.verified_only { 1i64 } else { 0i64 },
                    filter.tag,
                    eff_limit,
                    offset as i64
                ],
                |r| {
                    let mut s = Self::row_to_skill(r)?;
                    let tags_joined: String = r.get(14)?;
                    if !tags_joined.is_empty() {
                        s.tags = tags_joined.split('\x1f').map(|t| t.to_string()).collect();
                    }
                    Ok(s)
                },
            )
            .map_err(map_rusqlite_err)?;

        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(map_rusqlite_err)?);
        }
        Ok(CatalogPage {
            items,
            total_matching: total_matching.max(0) as usize,
            offset,
            limit,
        })
    }

    fn stats(&self) -> Result<CatalogStats, CatalogStoreError> {
        let (
            total_skills,
            total_repositories,
            total_tags,
            embedded_skills,
            fts_indexed_skills,
            index_status,
        ) = {
            let conn = self.lock_conn()?;
            let total_skills: i64 = conn
                .query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let total_repositories: i64 = conn
                .query_row("SELECT COUNT(*) FROM repositories", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let total_tags: i64 = conn
                .query_row("SELECT COUNT(DISTINCT tag) FROM skill_tags", [], |r| {
                    r.get(0)
                })
                .map_err(map_rusqlite_err)?;
            let embedded_skills: i64 = conn
                .query_row("SELECT COUNT(*) FROM skill_embeddings", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let fts_indexed_skills: i64 = conn
                .query_row("SELECT COUNT(*) FROM skills_fts", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let index_status: String = conn
                .query_row(
                    "SELECT status FROM index_metadata WHERE index_name = 'skills_fts'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_rusqlite_err)?
                .unwrap_or_else(|| "UNKNOWN".to_string());
            (
                total_skills,
                total_repositories,
                total_tags,
                embedded_skills,
                fts_indexed_skills,
                index_status,
            )
        };
        let db_size_bytes = self
            .db_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);

        Ok(CatalogStats {
            schema_version: self.schema_version()?,
            total_skills: total_skills.max(0) as usize,
            total_repositories: total_repositories.max(0) as usize,
            total_tags: total_tags.max(0) as usize,
            embedded_skills: embedded_skills.max(0) as usize,
            fts_indexed_skills: fts_indexed_skills.max(0) as usize,
            db_size_bytes,
            index_status,
        })
    }

    fn save_sync_checkpoint(
        &mut self,
        checkpoint: &CatalogSyncCheckpoint,
    ) -> Result<(), CatalogStoreError> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO sync_checkpoints(source, next_offset, total_reported, complete, updated_at)
            VALUES(?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(source) DO UPDATE SET
                next_offset = excluded.next_offset,
                total_reported = excluded.total_reported,
                complete = excluded.complete,
                updated_at = excluded.updated_at
            "#,
            params![
                checkpoint.source,
                checkpoint.next_offset as i64,
                checkpoint.total_reported.map(|v| v as i64),
                if checkpoint.complete { 1i64 } else { 0i64 },
                checkpoint.updated_at
            ],
        )
        .map_err(map_rusqlite_err)?;
        Ok(())
    }

    fn load_sync_checkpoint(
        &self,
        source: &str,
    ) -> Result<Option<CatalogSyncCheckpoint>, CatalogStoreError> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT source, next_offset, total_reported, complete, updated_at
             FROM sync_checkpoints WHERE source = ?1",
            params![source],
            |r| {
                let next_offset_i: i64 = r.get(1)?;
                let total_i: Option<i64> = r.get(2)?;
                let complete_i: i64 = r.get(3)?;
                Ok(CatalogSyncCheckpoint {
                    source: r.get(0)?,
                    next_offset: next_offset_i.max(0) as usize,
                    total_reported: total_i.map(|v| v.max(0) as usize),
                    complete: complete_i != 0,
                    updated_at: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(map_rusqlite_err)
    }
}

impl IndexBuilder for SqliteCatalogueStore {
    fn build_full_index(&mut self) -> Result<usize, CatalogStoreError> {
        self.rebuild_corrupted_index()
    }

    fn update_records(&mut self, skills: &[SkillMetadata]) -> Result<usize, CatalogStoreError> {
        self.upsert_batch(skills)
    }

    fn remove_records(&mut self, ids: &[String]) -> Result<usize, CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        let mut count = 0usize;
        for id in ids {
            validate_skill_id(id)?;
            count += tx
                .execute("DELETE FROM skills WHERE id = ?1", params![id])
                .map_err(map_rusqlite_err)?;
            tx.execute("DELETE FROM skills_fts WHERE id = ?1", params![id])
                .map_err(map_rusqlite_err)?;
        }
        if count > 0 {
            let total: i64 = tx
                .query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0))
                .map_err(map_rusqlite_err)?;
            let now = Utc::now().to_rfc3339();
            tx.execute(
                "UPDATE index_metadata SET doc_count = ?1, last_rebuilt_at = ?2 WHERE index_name = 'skills_fts'",
                params![total, now],
            )
            .map_err(map_rusqlite_err)?;
        }
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(count)
    }

    fn rebuild_corrupted_index(&mut self) -> Result<usize, CatalogStoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_rusqlite_err)?;
        tx.execute("DELETE FROM skills_fts", [])
            .map_err(map_rusqlite_err)?;
        let inserted = tx
            .execute(
                r#"
                INSERT INTO skills_fts(rowid, id, name, description, tags)
                SELECT s.rowid, s.id, s.name, s.description,
                       COALESCE((SELECT group_concat(st.tag, ' ') FROM skill_tags st WHERE st.skill_id = s.id), '')
                FROM skills s
                "#,
                [],
            )
            .map_err(map_rusqlite_err)?;
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO index_metadata(index_name, schema_version, doc_count, last_rebuilt_at, status)
             VALUES('skills_fts', ?1, ?2, ?3, 'READY')
             ON CONFLICT(index_name) DO UPDATE SET
                 doc_count = excluded.doc_count,
                 last_rebuilt_at = excluded.last_rebuilt_at,
                 status = 'READY'",
            params![CURRENT_SCHEMA_VERSION, inserted as i64, now],
        )
        .map_err(map_rusqlite_err)?;
        tx.commit().map_err(map_rusqlite_err)?;
        Ok(inserted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_skill(id: &str, name: &str, stars: u64, tags: &[&str]) -> SkillMetadata {
        SkillMetadata {
            id: id.to_string(),
            name: name.to_string(),
            slug: id.to_string(),
            description: format!("Skill {} for testing SQLite FTS5.", name),
            path: Some(format!("skills/test/{}/SKILL.md", id)),
            repository: Some("acme/skills".to_string()),
            skill_directory: Some(format!("skills/{}", id)),
            license: "Apache-2.0".to_string(),
            security_status: "approved".to_string(),
            verified: true,
            supported_agents: Some(vec!["antigravity".to_string()]),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            stars,
            registry: "test".to_string(),
            source: Some("test".to_string()),
        }
    }

    #[test]
    fn test_sqlite_crud_pagination_fts_and_json_roundtrip() {
        let temp_dir = std::env::temp_dir().join(format!("sqlite_m1_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("catalog.db");
        let json_path = temp_dir.join("export.json");

        {
            let mut store = SqliteCatalogueStore::open(&db_path).unwrap();
            assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

            let s1 = sample_skill("pg-opt", "Postgres Optimizer", 120, &["postgres", "sql"]);
            let s2 = sample_skill("rust-async", "Rust Async", 300, &["rust", "tokio"]);
            store.insert(&s1).unwrap();
            assert!(matches!(
                store.insert(&s1),
                Err(CatalogStoreError::AlreadyExists(_))
            ));
            store.upsert(&s2).unwrap();

            let fetched = store.get_by_id("pg-opt").unwrap().unwrap();
            assert_eq!(fetched.tags, vec!["postgres", "sql"]);

            let fts = store
                .search("postgres", &CatalogFilter::default(), 10)
                .unwrap();
            assert_eq!(fts.len(), 1);
            assert_eq!(fts[0].id, "pg-opt");

            let page = store
                .list_paginated(0, 1, &CatalogFilter::default())
                .unwrap();
            assert_eq!(page.total_matching, 2);
            assert_eq!(page.items[0].id, "rust-async");

            store
                .export_json_index(&json_path, "https://test.local")
                .unwrap();
            assert!(store.delete("pg-opt").unwrap());
            assert!(store.get_by_id("pg-opt").unwrap().is_none());
        }

        // Reopen & import JSON
        let mut store2 = SqliteCatalogueStore::open(&db_path).unwrap();
        let imported = store2.import_json_index(&json_path).unwrap();
        assert_eq!(imported, 2);
        assert_eq!(store2.stats().unwrap().total_skills, 2);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sqlite_corruption_invalid_schema_and_rollback() {
        let temp_dir =
            std::env::temp_dir().join(format!("sqlite_corrupt_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let corrupt_path = temp_dir.join("corrupt.db");
        std::fs::write(&corrupt_path, b"not a valid sqlite database file at all").unwrap();

        let err = SqliteCatalogueStore::open(&corrupt_path);
        assert!(matches!(err, Err(CatalogStoreError::Corrupted(_))));

        // Future schema version rejection
        let future_path = temp_dir.join("future.db");
        {
            let _store = SqliteCatalogueStore::open(&future_path).unwrap();
        }
        {
            let raw = Connection::open(&future_path).unwrap();
            raw.execute(
                "UPDATE catalogue_metadata SET value = '999' WHERE key = 'schema_version'",
                [],
            )
            .unwrap();
        }
        let err_ver = SqliteCatalogueStore::open(&future_path);
        assert!(matches!(
            err_ver,
            Err(CatalogStoreError::UnsupportedSchemaVersion {
                found: 999,
                expected: CURRENT_SCHEMA_VERSION
            })
        ));

        // Batch rollback on invalid skill metadata
        let valid_path = temp_dir.join("rollback.db");
        let mut store = SqliteCatalogueStore::open(&valid_path).unwrap();
        let good = sample_skill("good-1", "Good One", 10, &["rust"]);
        let bad = sample_skill("../bad", "Bad Traversal", 10, &["rust"]);
        assert!(matches!(
            store.upsert_batch(&[good, bad]),
            Err(CatalogStoreError::InvalidMetadata(_))
        ));
        assert_eq!(store.stats().unwrap().total_skills, 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sqlite_concurrent_readers_and_writers() {
        let temp_dir = std::env::temp_dir().join(format!("sqlite_conc_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("conc.db");
        {
            let _ = SqliteCatalogueStore::open(&db_path).unwrap();
        }

        let mut handles = Vec::new();
        for w in 0..4 {
            let p = db_path.clone();
            handles.push(std::thread::spawn(move || {
                let mut s = SqliteCatalogueStore::open(&p).unwrap();
                for i in 0..25 {
                    let sk = sample_skill(
                        &format!("w{}-{}", w, i),
                        "Concurrent Skill",
                        i as u64,
                        &["conc"],
                    );
                    s.upsert(&sk).unwrap();
                }
            }));
        }
        for _ in 0..2 {
            let p = db_path.clone();
            handles.push(std::thread::spawn(move || {
                let s = SqliteCatalogueStore::open(&p).unwrap();
                for _ in 0..20 {
                    let _ = s.stats().unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let final_store = SqliteCatalogueStore::open(&db_path).unwrap();
        assert_eq!(final_store.stats().unwrap().total_skills, 100);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_sqlite_security_injection_traversal_and_trust_preservation() {
        let mut store = SqliteCatalogueStore::open_in_memory().unwrap();

        // Path traversal in ID or path rejected
        let mut bad_id = sample_skill("../escape", "Bad", 1, &["rust"]);
        assert!(matches!(
            store.insert(&bad_id),
            Err(CatalogStoreError::InvalidMetadata(_))
        ));
        bad_id.id = "safe-id".to_string();
        bad_id.path = Some("../../etc/passwd".to_string());
        assert!(matches!(
            store.insert(&bad_id),
            Err(CatalogStoreError::InvalidMetadata(_))
        ));

        // Preserve REJECTED / QUARANTINED trust status without auto-approving
        let mut rejected = sample_skill("evil-skill", "Evil Skill", 9999, &["rust"]);
        rejected.security_status = "REJECTED".to_string();
        store.upsert(&rejected).unwrap();
        let fetched = store.get_by_id("evil-skill").unwrap().unwrap();
        assert_eq!(fetched.security_status, "REJECTED");

        // SQL injection string in search/filter cannot drop tables
        let sqli = store
            .search("'; DROP TABLE skills; --", &CatalogFilter::default(), 10)
            .unwrap();
        assert!(sqli.len() <= 1);
        assert_eq!(store.stats().unwrap().total_skills, 1);
    }

    #[test]
    fn test_sqlite_embedding_cache_corruption_doc_count_unicode_and_agents() {
        let mut store = SqliteCatalogueStore::open_in_memory().unwrap();
        let s1 = sample_skill("s1", "C Language", 10, &["c"]);
        let s2 = sample_skill("s2", "Café Parser", 20, &["unicode"]);
        store.upsert(&s1).unwrap();
        store.upsert(&s2).unwrap();
        assert_eq!(store.stats().unwrap().fts_indexed_skills, 2);

        // Single-char and Unicode FTS queries work
        let c_hits = store.search("C", &CatalogFilter::default(), 10).unwrap();
        assert!(c_hits.iter().any(|s| s.id == "s1"));
        let u_hits = store.search("café", &CatalogFilter::default(), 10).unwrap();
        assert_eq!(u_hits.len(), 1);
        assert_eq!(u_hits[0].id, "s2");

        // Delete updates doc_count
        assert!(store.delete("s2").unwrap());
        assert_eq!(store.stats().unwrap().fts_indexed_skills, 1);

        // Embedding upsert & corrupt row filtering
        store
            .upsert_embeddings_batch(&[StoredEmbedding {
                skill_id: "s1".to_string(),
                model_id: "minilm@rev1".to_string(),
                dims: 2,
                vector: vec![0.6, 0.8],
                content_sha256: "abc".to_string(),
            }])
            .unwrap();
        let got = store
            .get_embeddings_for_ids(&["s1".to_string()], "minilm@rev1")
            .unwrap();
        assert_eq!(got.len(), 1);

        // Corrupt vector_blob with NaN -> skipped on read
        {
            let conn = store.lock_conn().unwrap();
            let mut nan_blob = Vec::new();
            nan_blob.extend_from_slice(&f32::NAN.to_le_bytes());
            nan_blob.extend_from_slice(&1.0f32.to_le_bytes());
            conn.execute(
                "UPDATE skill_embeddings SET vector_blob = ?1 WHERE skill_id = 's1'",
                params![nan_blob],
            )
            .unwrap();
            // Malformed supported_agents_json -> fails closed to Some(vec![]) instead of None
            conn.execute(
                "UPDATE skills SET supported_agents_json = '{bad-json' WHERE id = 's1'",
                [],
            )
            .unwrap();
        }
        let got_corrupt = store
            .get_embeddings_for_ids(&["s1".to_string()], "minilm@rev1")
            .unwrap();
        assert!(got_corrupt.is_empty(), "NaN cache entry must be rejected");
        let fetched_s1 = store.get_by_id("s1").unwrap().unwrap();
        assert_eq!(fetched_s1.supported_agents, Some(Vec::new()));

        // Rebuild corrupted index restores doc_count and FTS entries
        {
            let conn = store.lock_conn().unwrap();
            conn.execute("DELETE FROM skills_fts", []).unwrap();
            conn.execute(
                "UPDATE index_metadata SET doc_count = 999 WHERE index_name = 'skills_fts'",
                [],
            )
            .unwrap();
        }
        let rebuilt = store.rebuild_corrupted_index().unwrap();
        assert_eq!(rebuilt, 1);
        let doc_count_meta: i64 = store
            .lock_conn()
            .unwrap()
            .query_row(
                "SELECT doc_count FROM index_metadata WHERE index_name = 'skills_fts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(doc_count_meta, 1);
    }
}
