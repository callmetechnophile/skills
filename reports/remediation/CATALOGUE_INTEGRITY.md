# Catalogue & Embedding Integrity — `skill-discovery` & `skill-ranking`

## Scope
- `crates/skill-discovery/src/sqlite_store.rs`
- `crates/skill-ranking/src/embedding_provider.rs`
- `crates/router-core/src/lib.rs` (`search_catalogue`, `embed_missing_candidates_with_fallback`)

## Fixes Implemented
1. **Embedding Cache Identity (`EMB-01`):**
   - Added `EmbeddingProvider::model_revision(&self) -> &str` (implemented on `OnnxEmbeddingProvider`).
   - `router-core::search_catalogue` and `embed_missing_candidates_with_fallback` key `skill_embeddings` by `"{model_id}@{model_revision}"` and reject empty `content_sha256`.
2. **Cache Corruption & Vector Validation (`EMB-02`):**
   - `SqliteCatalogueStore::get_embeddings_for_ids` rejects `dims_i <= 0`, truncated blobs, and non-finite (`NaN`/`Inf`) floats on read.
   - `router-core::search_catalogue` verifies `e.dims == prov.dimensions()` and `e.vector.len() == prov.dimensions()` before accepting cached vectors.
   - `embed_missing_candidates_with_fallback` falls back to per-item `embed_one` if `embed_batch` returns a mismatched vector count.
3. **SQLite Catalogue Consistency (`CAT-01`):**
   - `delete`, `upsert`, and `remove_records` now update `index_metadata.doc_count` transactionally.
   - `sanitize_fts_query` preserves Unicode alphanumeric tokens (`is_alphanumeric()`) and single-character queries (e.g., `"C"`) for FTS5 `unicode61`.
   - `row_to_skill` maps malformed `supported_agents_json` to `Some(Vec::new())` (fail-closed `LIMITED`) instead of `None`.

## Remaining Limitations
- `skill_embeddings` uses `skill_id TEXT PRIMARY KEY` (stores one active model per skill ID; switching models replaces the cached row).
- `list_paginated` queries tags per row, and `get_embeddings_for_ids` queries one ID per prepared-statement execution.
