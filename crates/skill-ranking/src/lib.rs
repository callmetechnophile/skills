use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use skill_registry::SkillMetadata;
use std::collections::HashMap;
use thiserror::Error;

pub mod embedding_provider;
pub mod retrieval_backend;

#[cfg(feature = "onnx")]
pub use embedding_provider::OnnxEmbeddingProvider;
pub use embedding_provider::{
    cosine_similarity_unit, validate_and_normalize_embedding, EmbeddingError, EmbeddingProvider,
    ModelManager, ModelManifest, TokenizedInput, WordPieceTokenizer, DEFAULT_EMBEDDING_DIMS,
    DEFAULT_INDEX_BATCH_SIZE, DEFAULT_MODEL_ID, MAX_BATCH_SIZE, MAX_INPUT_BYTES, MAX_SEQ_LEN,
};
pub use retrieval_backend::{
    ConfidenceBand, ConfidenceConfig, HybridRetrievalBackend, RetrievalBackend, RetrievalMode,
    RetrievalResponse,
};

#[derive(Error, Debug)]
pub enum RankingError {
    #[error("Ranking failed: {0}")]
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankingWeights {
    pub relevance: f32,
    pub completeness: f32,
    pub provenance: f32,
    pub security: f32,
    pub compatibility: f32,
}

impl Default for RankingWeights {
    fn default() -> Self {
        Self {
            relevance: 0.40,
            completeness: 0.20,
            provenance: 0.15,
            security: 0.15,
            compatibility: 0.10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawMetrics {
    pub lexical: f32,
    pub semantic: f32,
    pub security_score: f32,
    pub compatibility_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankingBreakdown {
    pub task_relevance: f32,
    pub capability_completeness: f32,
    pub provenance_maintenance: f32,
    pub security_trust: f32,
    pub runtime_compatibility: f32,
    pub raw_metrics: RawMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedSkill {
    pub skill: SkillMetadata,
    #[serde(rename = "relevanceScore")]
    pub relevance_score: f32,
    #[serde(rename = "confidenceScore", default)]
    pub confidence_score: f32,
    #[serde(rename = "scoreBreakdown")]
    pub score_breakdown: RankingBreakdown,
    #[serde(rename = "securityResult")]
    pub security_result: String,
    #[serde(rename = "compatibilityResult")]
    pub compatibility_result: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectionRecord {
    pub skill: SkillMetadata,
    pub reason: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankingResult {
    pub selected: Option<RankedSkill>,
    pub alternatives: Vec<RankedSkill>,
    pub ranked: Vec<RankedSkill>,
    pub rejections: Vec<RejectionRecord>,
}

pub struct LexicalMatcher {
    pub k1: f32,
    pub b: f32,
}

impl Default for LexicalMatcher {
    fn default() -> Self {
        Self { k1: 1.5, b: 0.75 }
    }
}

impl LexicalMatcher {
    fn is_combining_or_joiner(c: char) -> bool {
        matches!(
            c,
            '\u{0300}'..='\u{036F}'
                | '\u{0900}'..='\u{0903}'
                | '\u{093A}'..='\u{094F}'
                | '\u{0951}'..='\u{0957}'
                | '\u{0962}'..='\u{0963}'
                | '\u{0981}'..='\u{0983}'
                | '\u{09BC}'..='\u{09C4}'
                | '\u{09CB}'..='\u{09CD}'
                | '\u{0A01}'..='\u{0A03}'
                | '\u{0A3C}'..='\u{0A4D}'
                | '\u{0A81}'..='\u{0A83}'
                | '\u{0ABC}'..='\u{0ACD}'
                | '\u{0B01}'..='\u{0B03}'
                | '\u{0B3C}'..='\u{0B4D}'
                | '\u{0B82}'..='\u{0BCD}'
                | '\u{0C00}'..='\u{0C04}'
                | '\u{0C3E}'..='\u{0C4D}'
                | '\u{0C81}'..='\u{0C83}'
                | '\u{0CBC}'..='\u{0CCD}'
                | '\u{0D00}'..='\u{0D03}'
                | '\u{0D3B}'..='\u{0D4D}'
                | '\u{200C}'..='\u{200D}'
        )
    }

    fn is_token_char(c: char) -> bool {
        c.is_alphanumeric() || Self::is_combining_or_joiner(c) || matches!(c, '+' | '#' | '.' | '-')
    }

    pub fn tokenize(&self, text: &str) -> Vec<String> {
        let lower = text.to_lowercase();
        let raw: Vec<String> = lower
            .split(|c: char| !Self::is_token_char(c))
            .filter(|t| !t.is_empty() && t.chars().any(|c| c.is_alphanumeric()))
            .map(|s| s.to_string())
            .collect();
        let has_multi_ascii = raw.iter().any(|t| t.is_ascii() && t.chars().count() > 1);
        raw.into_iter()
            .filter(|t| !t.is_ascii() || !has_multi_ascii || t.chars().count() > 1)
            .collect()
    }

    fn scan_field_tokens(
        text: &str,
        weight: f32,
        query_tokens: &[String],
        query_bytes: &[&[u8]],
        min_q_len: usize,
        max_q_len: usize,
        q_tfs: &mut [f32],
    ) -> f32 {
        if text.is_ascii() && query_tokens.iter().all(|q| q.is_ascii()) {
            let mut field_len = 0.0f32;
            let bytes = text.as_bytes();
            let mut i = 0;
            let n = bytes.len();

            while i < n {
                while i < n && !TOKEN_BYTE_TABLE[bytes[i] as usize] {
                    i += 1;
                }
                let start = i;
                while i < n && TOKEN_BYTE_TABLE[bytes[i] as usize] {
                    i += 1;
                }
                let len = i - start;
                if len > 0 {
                    let tok = &bytes[start..i];
                    if tok.iter().any(|b| b.is_ascii_alphanumeric()) {
                        if len > 1 || min_q_len == 1 {
                            field_len += weight;
                        }
                        if len >= min_q_len && len <= max_q_len {
                            for (q_idx, qb) in query_bytes.iter().enumerate() {
                                if qb.len() == len && tok.eq_ignore_ascii_case(qb) {
                                    q_tfs[q_idx] += weight;
                                }
                            }
                        }
                    }
                }
            }
            return field_len;
        }

        let mut field_len = 0.0f32;
        let lower = text.to_lowercase();
        for tok in lower.split(|c: char| !Self::is_token_char(c)) {
            if tok.is_empty() || !tok.chars().any(|c| c.is_alphanumeric()) {
                continue;
            }
            if !tok.is_ascii() || tok.chars().count() > 1 || min_q_len == 1 {
                field_len += weight;
            }
            for (q_idx, q) in query_tokens.iter().enumerate() {
                if tok == q {
                    q_tfs[q_idx] += weight;
                }
            }
        }
        field_len
    }

    /// Compute `(bm25_score, idf_coverage)` pairs for each skill in `skills`.
    /// `idf_coverage` is in `[0.0, 1.0]` and measures the IDF-weighted fraction of query tokens matched.
    pub fn compute_bm25_with_coverage(
        &self,
        skills: &[SkillMetadata],
        query: &str,
    ) -> Vec<(f32, f32)> {
        let query_tokens = self.tokenize(query);
        if query_tokens.is_empty() || skills.is_empty() {
            return vec![(0.0, 0.0); skills.len()];
        }

        let query_bytes: Vec<&[u8]> = query_tokens.iter().map(|s| s.as_bytes()).collect();
        let min_q_len = query_bytes.iter().map(|b| b.len()).min().unwrap_or(0);
        let max_q_len = query_bytes.iter().map(|b| b.len()).max().unwrap_or(0);

        let n_docs = skills.len();
        let n = n_docs as f32;
        let q_len = query_bytes.len();

        let mut doc_lens = vec![0.0f32; n_docs];
        let mut doc_q_tfs = vec![0.0f32; n_docs * q_len];
        let mut df = vec![0.0f32; q_len];
        let mut total_doc_len = 0.0f32;

        for (doc_idx, s) in skills.iter().enumerate() {
            let row = &mut doc_q_tfs[doc_idx * q_len..(doc_idx + 1) * q_len];
            let mut dlen = Self::scan_field_tokens(
                &s.name,
                3.0,
                &query_tokens,
                &query_bytes,
                min_q_len,
                max_q_len,
                row,
            );
            for tag in &s.tags {
                dlen += Self::scan_field_tokens(
                    tag,
                    2.0,
                    &query_tokens,
                    &query_bytes,
                    min_q_len,
                    max_q_len,
                    row,
                );
            }
            dlen += Self::scan_field_tokens(
                &s.description,
                1.0,
                &query_tokens,
                &query_bytes,
                min_q_len,
                max_q_len,
                row,
            );

            if dlen == 0.0 {
                dlen = 1.0;
            }
            doc_lens[doc_idx] = dlen;
            total_doc_len += dlen;

            for (q_idx, &tf_val) in row.iter().enumerate() {
                if tf_val > 0.0 {
                    df[q_idx] += 1.0;
                }
            }
        }

        let avg_doc_len = total_doc_len / n;
        let idfs: Vec<f32> = df
            .iter()
            .map(|&d| ((1.0 + (n - d + 0.5) / (d + 0.5)).ln()).max(0.0))
            .collect();
        let total_idf: f32 = idfs.iter().sum();

        let norm_query = query.to_lowercase().trim().to_string();
        let mut results = Vec::with_capacity(n_docs);

        for (doc_idx, skill) in skills.iter().enumerate() {
            let doc_len = doc_lens[doc_idx];
            let row = &doc_q_tfs[doc_idx * q_len..(doc_idx + 1) * q_len];
            let mut score: f32 = 0.0;
            let mut matched_idf: f32 = 0.0;

            for q_idx in 0..q_len {
                let tf = row[q_idx];
                if tf == 0.0 {
                    continue;
                }
                matched_idf += idfs[q_idx];
                let num = tf * (self.k1 + 1.0);
                let denom = tf + self.k1 * (1.0 - self.b + self.b * (doc_len / avg_doc_len));
                score += idfs[q_idx] * (num / denom);
            }

            if contains_ascii_ignore_case(&skill.name, &norm_query) {
                score += 3.0;
                matched_idf = total_idf;
            }

            let idf_cov = if total_idf > 0.0 {
                (matched_idf / total_idf).clamp(0.0, 1.0)
            } else {
                0.0
            };

            results.push((score.max(0.0), idf_cov));
        }

        results
    }

    pub fn compute_bm25_scores(&self, skills: &[SkillMetadata], query: &str) -> Vec<f32> {
        self.compute_bm25_with_coverage(skills, query)
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    pub fn compute_bm25(&self, skills: &[SkillMetadata], query: &str) -> Vec<(SkillMetadata, f32)> {
        let scores = self.compute_bm25_scores(skills, query);
        skills.iter().cloned().zip(scores).collect()
    }
}

const TOKEN_BYTE_TABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut b = 0usize;
    while b < 256 {
        let byte = b as u8;
        table[b] = byte.is_ascii_alphanumeric()
            || byte == b'+'
            || byte == b'#'
            || byte == b'.'
            || byte == b'-';
        b += 1;
    }
    table
};

#[inline]
fn contains_ascii_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb))
}

pub struct EmbeddingMatcher;

impl Default for EmbeddingMatcher {
    fn default() -> Self {
        Self
    }
}

impl EmbeddingMatcher {
    fn to_ngram_vector(&self, text: &str, n: usize) -> HashMap<String, f32> {
        let chars: Vec<char> = text
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || LexicalMatcher::is_combining_or_joiner(*c))
            .collect();
        let mut vec = HashMap::new();
        if chars.is_empty() || n == 0 {
            return vec;
        }
        if chars.len() < n {
            let short: String = chars.into_iter().collect();
            *vec.entry(short).or_insert(0.0) += 1.0;
            return vec;
        }
        for window in chars.windows(n) {
            let gram: String = window.iter().collect();
            *vec.entry(gram).or_insert(0.0) += 1.0;
        }
        vec
    }

    fn cosine_similarity(&self, vec_a: &HashMap<String, f32>, vec_b: &HashMap<String, f32>) -> f32 {
        let mut dot = 0.0;
        let mut mag_a = 0.0;
        let mut mag_b = 0.0;

        for (k, v) in vec_a {
            mag_a += v * v;
            if let Some(other_v) = vec_b.get(k) {
                dot += v * other_v;
            }
        }
        for v in vec_b.values() {
            mag_b += v * v;
        }

        if mag_a == 0.0 || mag_b == 0.0 {
            return 0.0;
        }

        dot / (mag_a.sqrt() * mag_b.sqrt())
    }

    pub fn compute_similarity(
        &self,
        skills: &[SkillMetadata],
        query: &str,
    ) -> Vec<(SkillMetadata, f32)> {
        let q_len = query
            .chars()
            .filter(|c| c.is_alphanumeric() || LexicalMatcher::is_combining_or_joiner(*c))
            .count();
        let eff_n = q_len.clamp(1, 3);
        let query_vec = self.to_ngram_vector(query, eff_n);
        skills
            .iter()
            .map(|s| {
                let text = format!("{} {} {}", s.name, s.description, s.tags.join(" "));
                let doc_vec = self.to_ngram_vector(&text, eff_n);
                let sim = self.cosine_similarity(&query_vec, &doc_vec);
                (s.clone(), sim.clamp(0.0, 1.0))
            })
            .collect()
    }
}

pub struct HybridRanker {
    pub weights: RankingWeights,
    pub lexical_matcher: LexicalMatcher,
    pub embedding_matcher: EmbeddingMatcher,
    pub target_agent: String,
}

impl Default for HybridRanker {
    fn default() -> Self {
        Self::new("antigravity")
    }
}

impl HybridRanker {
    pub fn new(target_agent: &str) -> Self {
        Self {
            weights: RankingWeights::default(),
            lexical_matcher: LexicalMatcher::default(),
            embedding_matcher: EmbeddingMatcher,
            target_agent: target_agent.to_string(),
        }
    }

    fn score_completeness(&self, skill: &SkillMetadata) -> f32 {
        let mut score: f32 = 0.0;
        if skill.name.len() > 2 {
            score += 0.25;
        }
        if skill.description.len() > 15 {
            score += 0.35;
        }
        if !skill.tags.is_empty() {
            score += 0.20;
        }
        if skill.path.is_some() || skill.skill_directory.is_some() || skill.repository.is_some() {
            score += 0.20;
        }
        score.min(1.0)
    }

    fn score_provenance(&self, skill: &SkillMetadata) -> f32 {
        let mut score: f32 = 0.2;
        if skill.verified {
            score += 0.4;
        }
        if skill.source.as_deref() == Some("local") || skill.registry == "local" {
            score += 0.4;
        } else if let Some(repo) = &skill.repository {
            if repo.contains('/') {
                score += 0.2;
            }
        }

        let stars = skill.stars as f64;
        let star_bonus = (0.2_f64).min(stars.max(1.0).log10() / 20.0) as f32;
        score += star_bonus;
        score.min(1.0)
    }

    fn score_security(&self, skill: &SkillMetadata) -> f32 {
        let status = skill.security_status.to_uppercase();
        if status.contains("REJECTED") || status.contains("QUARANTINED") {
            0.0
        } else if status.contains("RESTRICTED") {
            0.3
        } else if status.contains("UNSCANNED") {
            0.5
        } else if status.contains("APPROVED") || status.contains("LOCAL") {
            1.0
        } else {
            0.5
        }
    }

    fn score_compatibility(&self, skill: &SkillMetadata, target_agent: &str) -> f32 {
        let agents = match &skill.supported_agents {
            Some(a) => a,
            None => return 0.9,
        };
        let agent_lower = target_agent.to_lowercase();
        if agents
            .iter()
            .any(|a| a == "*" || a.to_lowercase() == agent_lower)
        {
            1.0
        } else {
            0.1
        }
    }

    pub fn rank(
        &self,
        skills: &[SkillMetadata],
        query: &str,
        target_agent: Option<&str>,
        strict_compatibility: bool,
    ) -> RankingResult {
        let empty_res = RankingResult {
            selected: None,
            alternatives: vec![],
            ranked: vec![],
            rejections: vec![],
        };

        if skills.is_empty() || query.trim().is_empty() {
            return empty_res;
        }

        let agent = target_agent.unwrap_or(&self.target_agent);
        let lexical_scores = self.lexical_matcher.compute_bm25_scores(skills, query);
        let max_lexical = lexical_scores.iter().copied().fold(1.0_f32, f32::max);

        let semantic_results = self.embedding_matcher.compute_similarity(skills, query);
        let semantic_map: HashMap<String, f32> = semantic_results
            .into_iter()
            .map(|(s, score)| (s.id.clone(), score))
            .collect();

        let mut scored = Vec::new();
        let mut rejections = Vec::new();

        for (skill_ref, raw_lexical) in skills.iter().zip(lexical_scores) {
            let skill = skill_ref.clone();
            let norm_lexical = (raw_lexical / max_lexical).min(1.0);
            let raw_semantic = semantic_map.get(&skill.id).copied().unwrap_or(0.0);

            let relevance_score = (norm_lexical * 0.6) + (raw_semantic * 0.4);
            let completeness_score = self.score_completeness(&skill);
            let provenance_score = self.score_provenance(&skill);
            let security_score = self.score_security(&skill);
            let compatibility_score = self.score_compatibility(&skill, agent);

            if security_score == 0.0 {
                rejections.push(RejectionRecord {
                    skill: skill.clone(),
                    reason: "SECURITY_REJECTION".to_string(),
                    details: format!(
                        "Skill has untrusted security status: {}",
                        skill.security_status
                    ),
                });
                continue;
            }

            if compatibility_score < 0.2 && strict_compatibility {
                rejections.push(RejectionRecord {
                    skill: skill.clone(),
                    reason: "INCOMPATIBLE_RUNTIME".to_string(),
                    details: format!("Skill does not support target agent '{}'", agent),
                });
                continue;
            }

            let total_score = (relevance_score * self.weights.relevance)
                + (completeness_score * self.weights.completeness)
                + (provenance_score * self.weights.provenance)
                + (security_score * self.weights.security)
                + (compatibility_score * self.weights.compatibility);

            if relevance_score <= 0.01 && !query.contains('*') {
                continue;
            }

            let rounded_total = (total_score * 1000.0).round() / 1000.0;
            scored.push(RankedSkill {
                skill: skill.clone(),
                relevance_score: rounded_total,
                confidence_score: (relevance_score.clamp(0.0, 1.0) * 10000.0).round() / 10000.0,
                score_breakdown: RankingBreakdown {
                    task_relevance: ((relevance_score * self.weights.relevance) * 1000.0).round()
                        / 1000.0,
                    capability_completeness: ((completeness_score * self.weights.completeness)
                        * 1000.0)
                        .round()
                        / 1000.0,
                    provenance_maintenance: ((provenance_score * self.weights.provenance) * 1000.0)
                        .round()
                        / 1000.0,
                    security_trust: ((security_score * self.weights.security) * 1000.0).round()
                        / 1000.0,
                    runtime_compatibility: ((compatibility_score * self.weights.compatibility)
                        * 1000.0)
                        .round()
                        / 1000.0,
                    raw_metrics: RawMetrics {
                        lexical: (raw_lexical * 100.0).round() / 100.0,
                        semantic: (raw_semantic * 100.0).round() / 100.0,
                        security_score,
                        compatibility_score,
                    },
                },
                security_result: if security_score >= 0.8 {
                    "APPROVED".to_string()
                } else if security_score >= 0.3 {
                    "RESTRICTED".to_string()
                } else {
                    "REJECTED".to_string()
                },
                compatibility_result: if compatibility_score >= 0.5 {
                    "COMPATIBLE".to_string()
                } else {
                    "INCOMPATIBLE".to_string()
                },
            });
        }

        scored.sort_by(|a, b| {
            let ord = match (a.relevance_score.is_finite(), b.relevance_score.is_finite()) {
                (true, true) => b
                    .relevance_score
                    .partial_cmp(&a.relevance_score)
                    .unwrap_or(std::cmp::Ordering::Equal),
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (false, false) => std::cmp::Ordering::Equal,
            };
            ord.then_with(|| a.skill.id.cmp(&b.skill.id))
        });

        let selected = scored.first().cloned();
        let alternatives = if scored.len() > 1 {
            scored[1..].iter().take(5).cloned().collect()
        } else {
            vec![]
        };

        RankingResult {
            selected,
            alternatives,
            ranked: scored,
            rejections,
        }
    }
}

#[async_trait]
pub trait SkillRanker: Send + Sync {
    async fn rank_candidates(
        &self,
        candidates: &[SkillMetadata],
        query: &str,
        target_agent: &str,
    ) -> Result<RankingResult, RankingError>;
}

#[async_trait]
impl SkillRanker for HybridRanker {
    async fn rank_candidates(
        &self,
        candidates: &[SkillMetadata],
        query: &str,
        target_agent: &str,
    ) -> Result<RankingResult, RankingError> {
        Ok(self.rank(candidates, query, Some(target_agent), true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ranking_bm25_and_hybrid() {
        let ranker = HybridRanker::new("antigravity");
        let skills = vec![
            SkillMetadata {
                id: "sort-the-issue".to_string(),
                name: "sort-the-issue".to_string(),
                slug: "sort-the-issue".to_string(),
                description: "Mandatory triage and decomposition".to_string(),
                path: Some("skills/core/sort-the-issue/SKILL.md".to_string()),
                repository: Some("callmetechnophile/skills".to_string()),
                skill_directory: Some("sort-the-issue".to_string()),
                license: "Apache-2.0".to_string(),
                security_status: "approved-local".to_string(),
                verified: true,
                supported_agents: Some(vec!["antigravity".to_string()]),
                tags: vec!["core".to_string(), "triage".to_string()],
                stars: 50,
                registry: "local".to_string(),
                source: Some("local".to_string()),
            },
            SkillMetadata {
                id: "unrelated".to_string(),
                name: "unrelated".to_string(),
                slug: "unrelated".to_string(),
                description: "Does something completely different".to_string(),
                path: None,
                repository: None,
                skill_directory: None,
                license: "MIT".to_string(),
                security_status: "approved-local".to_string(),
                verified: true,
                supported_agents: None,
                tags: vec![],
                stars: 0,
                registry: "local".to_string(),
                source: None,
            },
        ];

        let result = ranker.rank(
            &skills,
            "sort-the-issue triage decomposition",
            Some("antigravity"),
            true,
        );
        assert!(result.selected.is_some());
        assert_eq!(result.selected.unwrap().skill.id, "sort-the-issue");
    }

    #[test]
    fn test_hybrid_ranker_edge_cases_and_coverage() {
        let ranker = HybridRanker::new("antigravity");
        assert!(ranker.rank(&[], "postgres", None, true).ranked.is_empty());

        let skills = vec![
            SkillMetadata {
                id: "rejected-skill".to_string(),
                name: "Postgres".to_string(),
                description: "Postgres tuning".to_string(),
                security_status: "REJECTED".to_string(),
                ..Default::default()
            },
            SkillMetadata {
                id: "codex-only".to_string(),
                name: "Postgres".to_string(),
                description: "Postgres tuning".to_string(),
                security_status: "approved".to_string(),
                supported_agents: Some(vec!["codex".to_string()]),
                ..Default::default()
            },
            SkillMetadata {
                id: "valid".to_string(),
                name: "Postgres".to_string(),
                description: "Postgres tuning".to_string(),
                security_status: "approved".to_string(),
                supported_agents: Some(vec!["antigravity".to_string()]),
                ..Default::default()
            },
        ];

        assert!(ranker.rank(&skills, "   ", None, true).ranked.is_empty());

        let strict_res = ranker.rank(&skills, "postgres tuning", Some("antigravity"), true);
        assert_eq!(strict_res.ranked.len(), 1);
        assert_eq!(strict_res.ranked[0].skill.id, "valid");
        assert_eq!(strict_res.rejections.len(), 2);

        let relaxed_res = ranker.rank(&skills, "postgres tuning", Some("antigravity"), false);
        assert_eq!(relaxed_res.ranked.len(), 2);

        let matcher = LexicalMatcher::default();
        assert_eq!(
            matcher.compute_bm25_with_coverage(&skills, ""),
            vec![(0.0, 0.0); 3]
        );
        let cov = matcher.compute_bm25_with_coverage(&skills, "postgres tuning");
        assert!(cov[2].0 > 0.0 && cov[2].1 > 0.99);
    }

    #[test]
    fn test_unicode_cjk_indic_accented_and_single_char_tokenization() {
        let matcher = LexicalMatcher::default();
        assert_eq!(matcher.tokenize("---"), Vec::<String>::new());
        assert_eq!(matcher.tokenize("c"), vec!["c"]);
        assert_eq!(matcher.tokenize("日本語"), vec!["日本語"]);
        assert_eq!(matcher.tokenize("हिन्दी"), vec!["हिन्दी"]);
        assert_eq!(matcher.tokenize("café rust"), vec!["café", "rust"]);

        let unicode_skills = vec![
            SkillMetadata {
                id: "s-c".to_string(),
                name: "C".to_string(),
                description: "C systems programming".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
            SkillMetadata {
                id: "s-cjk".to_string(),
                name: "日本語ガイド".to_string(),
                description: "日本語 テキスト処理".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
            SkillMetadata {
                id: "s-indic".to_string(),
                name: "हिन्दी".to_string(),
                description: "हिन्दी भाषा उपकरण".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
            SkillMetadata {
                id: "s-latin".to_string(),
                name: "Café".to_string(),
                description: "Résumé parser in café".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
        ];

        let c_scores = matcher.compute_bm25_with_coverage(&unicode_skills, "c");
        assert!(c_scores[0].0 > 0.0);

        let cjk_scores = matcher.compute_bm25_with_coverage(&unicode_skills, "日本語");
        assert!(cjk_scores[1].0 > 0.0);

        let indic_scores = matcher.compute_bm25_with_coverage(&unicode_skills, "हिन्दी");
        assert!(indic_scores[2].0 > 0.0);

        let latin_scores = matcher.compute_bm25_with_coverage(&unicode_skills, "café");
        assert!(latin_scores[3].0 > 0.0);

        let emb = EmbeddingMatcher;
        let sim_cjk = emb.compute_similarity(&unicode_skills, "日本語");
        assert!(sim_cjk[1].1 > 0.0);
        let sim_single = emb.compute_similarity(&unicode_skills, "c");
        assert!(sim_single[0].1 > 0.0);

        // Deterministic tie-breaking in HybridRanker with NaN weight sanitized
        let mut ranker = HybridRanker::new("antigravity");
        ranker.weights.relevance = f32::NAN;
        let equal_skills = vec![
            SkillMetadata {
                id: "z-skill".to_string(),
                name: "rust".to_string(),
                description: "rust tool".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
            SkillMetadata {
                id: "a-skill".to_string(),
                name: "rust".to_string(),
                description: "rust tool".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            },
        ];
        let tied = ranker.rank(&equal_skills, "rust", None, false);
        assert_eq!(tied.ranked.len(), 2);
        assert_eq!(tied.ranked[0].skill.id, "a-skill");
        assert_eq!(tied.ranked[1].skill.id, "z-skill");
    }
}
