use crate::embedding_provider::{cosine_similarity_unit, EmbeddingProvider};
use crate::{
    EmbeddingMatcher, LexicalMatcher, RankedSkill, RankingBreakdown, RankingError, RawMetrics,
};
use skill_registry::SkillMetadata;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RetrievalMode {
    LexicalOnly,
    HybridLexicalAndNgram,
    HybridLexicalAndNeural { neural_weight: f32 },
    HybridRrf { neural_weight: f32, rrf_k: f32 },
    HybridCalibrated { neural_weight: f32 },
}

/// Documented absolute confidence band for retrieval outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceBand {
    /// Strong absolute semantic and/or lexical evidence (`>= 0.65`).
    High,
    /// Moderate, usable evidence (`0.42..0.65`).
    Medium,
    /// Weak or ambiguous evidence (`0.25..0.42`); abstains by default.
    Low,
    /// Insufficient evidence (`< 0.25`, empty catalogue/query, or no matches); abstains.
    #[default]
    Insufficient,
}

impl ConfidenceBand {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Insufficient => "insufficient",
        }
    }
}

/// Thresholds for absolute confidence calibration and out-of-domain abstention.
///
/// Thresholds are selected on the V0.5 `tune` split (`benchmarks/v0.5/real_queries_v3.json`),
/// where negative queries have raw neural cosine similarity `<= 0.3655` and positive queries
/// have raw cosine similarity `>= 0.4722`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConfidenceConfig {
    /// Minimum absolute confidence required to return recommendations (`0.42` default).
    pub abstention_threshold: f32,
    /// Threshold separating `Medium` and `High` confidence bands (`0.65` default).
    pub high_threshold: f32,
    /// Threshold separating `Insufficient` and `Low` confidence bands (`0.25` default).
    pub low_threshold: f32,
    /// BM25 saturation constant `K` in `raw_bm25 / (raw_bm25 + K)` (`6.0` default).
    pub lexical_saturation_k: f32,
}

impl Default for ConfidenceConfig {
    fn default() -> Self {
        Self {
            abstention_threshold: 0.42,
            high_threshold: 0.65,
            low_threshold: 0.25,
            lexical_saturation_k: 6.0,
        }
    }
}

impl ConfidenceConfig {
    pub fn band_for(&self, confidence: f32) -> ConfidenceBand {
        if confidence >= self.high_threshold {
            ConfidenceBand::High
        } else if confidence >= self.abstention_threshold {
            ConfidenceBand::Medium
        } else if confidence >= self.low_threshold {
            ConfidenceBand::Low
        } else {
            ConfidenceBand::Insufficient
        }
    }
}

/// Response returned by [`RetrievalBackend::search`], including calibrated abstention metadata.
///
/// ## Candidate-Level Abstention Policy
/// 1. Candidates are sorted deterministically by `relevance_score` descending (`skill.id` ascending).
/// 2. `top_confidence` is the `confidence_score` of the rank-1 candidate (`ranked[0]`), or `0.0` if empty.
/// 3. If `top_confidence < ConfidenceConfig::default().abstention_threshold` (`0.42`), the backend
///    **abstains** (`abstained = true`, `ranked` is cleared, `abstention_reason = Some(...)`), even if
///    a lower-ranked candidate has `confidence_score >= 0.42`.
/// 4. If `abstained == false`, any tail candidates with `confidence_score < abstention_threshold` are
///    filtered out before `truncate(limit)`, preserving deterministic ordering.
#[derive(Debug, Clone)]
pub struct RetrievalResponse {
    pub ranked: Vec<RankedSkill>,
    pub mode_used: String,
    pub fallback_used: bool,
    pub fallback_reason: Option<String>,
    pub abstained: bool,
    pub confidence_band: ConfidenceBand,
    pub top_confidence: f32,
    pub abstention_reason: Option<String>,
}

pub trait RetrievalBackend: Send + Sync {
    fn search(
        &self,
        query: &str,
        candidates: &[SkillMetadata],
        cached_embeddings: &HashMap<String, Vec<f32>>,
        target_agent: &str,
        limit: usize,
    ) -> Result<RetrievalResponse, RankingError>;
}

pub struct HybridRetrievalBackend<'a> {
    pub mode: RetrievalMode,
    pub neural_provider: Option<&'a dyn EmbeddingProvider>,
}

impl<'a> RetrievalBackend for HybridRetrievalBackend<'a> {
    fn search(
        &self,
        query: &str,
        candidates: &[SkillMetadata],
        cached_embeddings: &HashMap<String, Vec<f32>>,
        target_agent: &str,
        limit: usize,
    ) -> Result<RetrievalResponse, RankingError> {
        let cfg = ConfidenceConfig::default();
        if limit == 0 {
            return Ok(RetrievalResponse {
                ranked: vec![],
                mode_used: "empty".to_string(),
                fallback_used: false,
                fallback_reason: None,
                abstained: true,
                confidence_band: ConfidenceBand::Insufficient,
                top_confidence: 0.0,
                abstention_reason: Some(
                    "Result limit is 0; no recommendations requested".to_string(),
                ),
            });
        }
        if candidates.is_empty() {
            return Ok(RetrievalResponse {
                ranked: vec![],
                mode_used: "empty".to_string(),
                fallback_used: false,
                fallback_reason: None,
                abstained: true,
                confidence_band: ConfidenceBand::Insufficient,
                top_confidence: 0.0,
                abstention_reason: Some(
                    "Empty skill catalogue; no candidates available".to_string(),
                ),
            });
        }
        if query.trim().is_empty() {
            return Ok(RetrievalResponse {
                ranked: vec![],
                mode_used: "empty".to_string(),
                fallback_used: false,
                fallback_reason: None,
                abstained: true,
                confidence_band: ConfidenceBand::Insufficient,
                top_confidence: 0.0,
                abstention_reason: Some("Empty or whitespace-only query".to_string()),
            });
        }

        // Deduplicate candidates by skill ID (preserving first occurrence) so duplicate entries
        // cannot skew BM25 DF/N or emit duplicate ranked results.
        let mut seen_ids = std::collections::HashSet::with_capacity(candidates.len());
        let deduped_owned: Vec<SkillMetadata>;
        let candidates: &[SkillMetadata] = if candidates.iter().all(|c| seen_ids.insert(&c.id)) {
            candidates
        } else {
            seen_ids.clear();
            let mut seen = std::collections::HashSet::with_capacity(candidates.len());
            deduped_owned = candidates
                .iter()
                .filter(|c| seen.insert(c.id.clone()))
                .cloned()
                .collect();
            &deduped_owned
        };

        let lexical = LexicalMatcher::default();
        let query_tokens = lexical.tokenize(query);
        let bm25_with_cov = lexical.compute_bm25_with_coverage(candidates, query);
        let bm25_scores: Vec<f32> = bm25_with_cov.iter().map(|(s, _)| *s).collect();
        let idf_coverages: Vec<f32> = bm25_with_cov.iter().map(|(_, c)| *c).collect();
        let max_raw_bm25 = bm25_scores.iter().copied().fold(0.0_f32, f32::max);
        let max_bm25 = max_raw_bm25.max(1.0_f32);

        let mut fallback_used = false;
        let mut fallback_reason = None;
        let mut mode_used = "lexical-bm25".to_string();

        let (semantic_scores, semantic_weight, use_rrf, rrf_k, use_calibrated) = match self.mode {
            RetrievalMode::LexicalOnly => {
                (vec![0.0f32; candidates.len()], 0.0f32, false, 60.0, false)
            }
            RetrievalMode::HybridLexicalAndNgram => {
                mode_used = "hybrid-bm25-ngram".to_string();
                let ngram = EmbeddingMatcher;
                let sims = ngram.compute_similarity(candidates, query);
                (
                    sims.into_iter().map(|(_, s)| s).collect(),
                    0.4f32,
                    false,
                    60.0,
                    false,
                )
            }
            RetrievalMode::HybridLexicalAndNeural { neural_weight }
            | RetrievalMode::HybridRrf { neural_weight, .. }
            | RetrievalMode::HybridCalibrated { neural_weight } => {
                let w = if neural_weight.is_finite() {
                    neural_weight.clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let (is_rrf, k, is_cal) = match self.mode {
                    RetrievalMode::HybridRrf { rrf_k, .. } => {
                        let safe_k = if rrf_k.is_finite() {
                            rrf_k.max(1.0)
                        } else {
                            60.0
                        };
                        (true, safe_k, false)
                    }
                    RetrievalMode::HybridCalibrated { .. } => (false, 60.0, true),
                    _ => (false, 60.0, false),
                };
                if let Some(provider) = self.neural_provider {
                    match provider.embed_one(query) {
                        Ok(q_vec) => {
                            mode_used = if is_rrf {
                                format!("hybrid-rrf({})", provider.model_id())
                            } else if is_cal {
                                format!("hybrid-calibrated({})", provider.model_id())
                            } else if (w - 1.0).abs() < 1e-6 {
                                format!("neural-only({})", provider.model_id())
                            } else {
                                format!("hybrid-bm25-neural({})", provider.model_id())
                            };
                            let mut sims = Vec::with_capacity(candidates.len());
                            for sk in candidates {
                                if let Some(doc_vec) = cached_embeddings.get(&sk.id) {
                                    sims.push(cosine_similarity_unit(&q_vec, doc_vec).max(0.0));
                                } else {
                                    sims.push(0.0);
                                }
                            }
                            (sims, w, is_rrf, k, is_cal)
                        }
                        Err(e) => {
                            fallback_used = true;
                            fallback_reason = Some(format!(
                                "Neural inference unavailable ({}); fell back to deterministic BM25",
                                e
                            ));
                            (vec![0.0f32; candidates.len()], 0.0f32, false, 60.0, false)
                        }
                    }
                } else {
                    fallback_used = true;
                    fallback_reason = Some(
                        "No neural EmbeddingProvider configured; fell back to deterministic BM25"
                            .to_string(),
                    );
                    (vec![0.0f32; candidates.len()], 0.0f32, false, 60.0, false)
                }
            }
        };

        // Precompute deterministic ranks for RRF when active
        let n = candidates.len();
        let mut bm25_ranks = vec![n; n];
        let mut sem_ranks = vec![n; n];
        if use_rrf && !fallback_used {
            let mut bm25_idx: Vec<(usize, f32)> = bm25_scores
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, s)| *s > 0.0)
                .collect();
            bm25_idx.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| candidates[a.0].id.cmp(&candidates[b.0].id))
            });
            for (rank, (idx, _)) in bm25_idx.into_iter().enumerate() {
                bm25_ranks[idx] = rank;
            }

            let mut sem_idx: Vec<(usize, f32)> =
                semantic_scores.iter().copied().enumerate().collect();
            sem_idx.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| candidates[a.0].id.cmp(&candidates[b.0].id))
            });
            for (rank, (idx, _)) in sem_idx.into_iter().enumerate() {
                sem_ranks[idx] = rank;
            }
        }

        let mut ranked = Vec::with_capacity(candidates.len());
        let agent_lower = target_agent.to_lowercase();
        let is_ngram_mode = matches!(self.mode, RetrievalMode::HybridLexicalAndNgram);
        let uses_neural_active = !fallback_used
            && matches!(
                self.mode,
                RetrievalMode::HybridLexicalAndNeural { .. }
                    | RetrievalMode::HybridRrf { .. }
                    | RetrievalMode::HybridCalibrated { .. }
            );

        for (idx, (((sk, raw_bm25), idf_cov), raw_sem)) in candidates
            .iter()
            .zip(bm25_scores)
            .zip(idf_coverages)
            .zip(semantic_scores)
            .enumerate()
        {
            let status_up = sk.security_status.to_uppercase();
            if status_up.contains("REJECTED") || status_up.contains("QUARANTINED") {
                continue;
            }
            let compat = match &sk.supported_agents {
                None => 0.9,
                Some(agents) => {
                    if agents
                        .iter()
                        .any(|a| a == "*" || a.to_lowercase() == agent_lower)
                    {
                        1.0
                    } else {
                        0.1
                    }
                }
            };
            let norm_bm25 = (raw_bm25 / max_bm25).min(1.0);
            let bm25_sat = if raw_bm25 > 0.0 {
                (raw_bm25 / (raw_bm25 + cfg.lexical_saturation_k)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let abs_lex = if raw_bm25 > 0.0 {
                (0.60 * idf_cov + 0.40 * bm25_sat).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let abs_sem = raw_sem.clamp(0.0, 1.0);
            let abs_conf = if uses_neural_active {
                (abs_sem + 0.15 * abs_lex * (1.0 - abs_sem)).clamp(0.0, 1.0)
            } else if is_ngram_mode {
                (0.45 * abs_sem + 0.55 * abs_lex).clamp(0.0, 1.0)
            } else {
                abs_lex
            };

            let relevance = if use_rrf && !fallback_used {
                let r_bm25 = if bm25_ranks[idx] < n {
                    1.0 / (rrf_k + bm25_ranks[idx] as f32 + 1.0)
                } else {
                    0.0
                };
                let r_sem = 1.0 / (rrf_k + sem_ranks[idx] as f32 + 1.0);
                let max_rrf = 1.0 / (rrf_k + 1.0);
                ((r_bm25 * (1.0 - semantic_weight) + r_sem * semantic_weight) / max_rrf).min(1.0)
            } else if use_calibrated && !fallback_used {
                (abs_lex * (1.0 - semantic_weight) + abs_sem * semantic_weight).clamp(0.0, 1.0)
            } else {
                norm_bm25 * (1.0 - semantic_weight) + raw_sem * semantic_weight
            };

            let score = if use_calibrated && !fallback_used {
                if abs_conf < cfg.abstention_threshold {
                    relevance * 0.65
                } else {
                    (relevance * 0.85) + (if sk.verified { 0.05 } else { 0.0 }) + (compat * 0.10)
                }
            } else {
                (relevance * 0.65) + (if sk.verified { 0.15 } else { 0.05 }) + (compat * 0.20)
            };

            ranked.push(RankedSkill {
                skill: sk.clone(),
                relevance_score: (score * 10000.0).round() / 10000.0,
                confidence_score: (abs_conf * 10000.0).round() / 10000.0,
                score_breakdown: RankingBreakdown {
                    task_relevance: relevance,
                    capability_completeness: if sk.description.is_empty() { 0.3 } else { 1.0 },
                    provenance_maintenance: if sk.verified { 0.8 } else { 0.4 },
                    security_trust: 1.0,
                    runtime_compatibility: compat,
                    raw_metrics: RawMetrics {
                        lexical: norm_bm25,
                        semantic: raw_sem,
                        security_score: 1.0,
                        compatibility_score: compat,
                    },
                },
                security_result: "ALLOWED".to_string(),
                compatibility_result: if compat >= 0.5 {
                    "COMPATIBLE".to_string()
                } else {
                    "LIMITED".to_string()
                },
            });
        }

        ranked.sort_by(|a, b| {
            b.relevance_score
                .partial_cmp(&a.relevance_score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.skill.id.cmp(&b.skill.id))
        });

        let top_confidence = ranked.first().map(|r| r.confidence_score).unwrap_or(0.0);
        let confidence_band = cfg.band_for(top_confidence);

        let (abstained, abstention_reason) = if ranked.is_empty() {
            (
                true,
                Some("All candidates were filtered by security policy".to_string()),
            )
        } else if !uses_neural_active && !is_ngram_mode && query_tokens.is_empty() {
            (
                true,
                Some("Query contains no indexable lexical tokens".to_string()),
            )
        } else if !uses_neural_active && !is_ngram_mode && max_raw_bm25 <= 0.0 {
            (
                true,
                Some("No lexical matches found in skill catalogue".to_string()),
            )
        } else if top_confidence < cfg.abstention_threshold {
            let reason = if uses_neural_active {
                let top_sem = ranked
                    .first()
                    .map(|r| r.score_breakdown.raw_metrics.semantic)
                    .unwrap_or(0.0);
                if top_sem < 0.25 && max_raw_bm25 > 0.0 {
                    format!(
                        "Conflicting lexical and semantic evidence (top_confidence={:.4} < {:.2}, semantic={:.4})",
                        top_confidence, cfg.abstention_threshold, top_sem
                    )
                } else {
                    format!(
                        "Weak semantic and lexical evidence (top_confidence={:.4} < {:.2})",
                        top_confidence, cfg.abstention_threshold
                    )
                }
            } else {
                format!(
                    "Insufficient lexical evidence (top_confidence={:.4} < {:.2})",
                    top_confidence, cfg.abstention_threshold
                )
            };
            (true, Some(reason))
        } else {
            (false, None)
        };

        if abstained {
            ranked.clear();
        } else {
            ranked.retain(|r| r.confidence_score >= cfg.abstention_threshold);
            ranked.truncate(limit);
        }

        Ok(RetrievalResponse {
            ranked,
            mode_used,
            fallback_used,
            fallback_reason,
            abstained,
            confidence_band,
            top_confidence: (top_confidence * 10000.0).round() / 10000.0,
            abstention_reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedding_provider::EmbeddingError;

    struct MockNeuralProvider;
    impl EmbeddingProvider for MockNeuralProvider {
        fn model_id(&self) -> &str {
            "mock-minilm"
        }
        fn dimensions(&self) -> usize {
            3
        }
        fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
            Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0]).collect())
        }
    }

    #[test]
    fn test_hybrid_neural_ranking_and_bm25_fallback() {
        let s1 = SkillMetadata {
            id: "s1".to_string(),
            name: "Database Tuning".to_string(),
            description: "Relational query plan optimization".to_string(),
            security_status: "approved".to_string(),
            ..Default::default()
        };
        let s2 = SkillMetadata {
            id: "s2".to_string(),
            name: "Unrelated".to_string(),
            description: "Graphics rendering".to_string(),
            security_status: "approved".to_string(),
            ..Default::default()
        };
        let mut cache = HashMap::new();
        cache.insert("s1".to_string(), vec![1.0, 0.0, 0.0]);
        cache.insert("s2".to_string(), vec![0.0, 1.0, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridLexicalAndNeural { neural_weight: 0.5 },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "sql optimization",
                &[s1.clone(), s2.clone()],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(!res.fallback_used);
        assert_eq!(res.ranked[0].skill.id, "s1");

        // Fallback when provider is None
        let fallback_backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridLexicalAndNeural { neural_weight: 0.5 },
            neural_provider: None,
        };
        let fb = fallback_backend
            .search("Database", &[s1, s2], &cache, "antigravity", 5)
            .unwrap();
        assert!(fb.fallback_used);
        assert_eq!(fb.ranked[0].skill.id, "s1");
    }

    #[test]
    fn test_calibrated_and_rrf_fix_bm25_scale_domination() {
        // s_sem has high semantic similarity (1.0) and zero lexical match;
        // s_kw has a single keyword match (norm_bm25 = 1.0) and low semantic similarity (0.2).
        let s_sem = SkillMetadata {
            id: "s_sem".to_string(),
            name: "Query Planner".to_string(),
            description: "B-tree index tuning and vacuum".to_string(),
            security_status: "approved".to_string(),
            ..Default::default()
        };
        let s_kw = SkillMetadata {
            id: "s_kw".to_string(),
            name: "Database".to_string(),
            description: "Unrelated graphics".to_string(),
            security_status: "approved".to_string(),
            ..Default::default()
        };
        let mut candidates = vec![s_sem.clone(), s_kw.clone()];
        let mut cache = HashMap::new();
        cache.insert("s_sem".to_string(), vec![0.98, 0.2, 0.0]);
        cache.insert("s_kw".to_string(), vec![0.2, 0.98, 0.0]);
        for i in 0..200 {
            let id = format!("dist_{:03}", i);
            candidates.push(SkillMetadata {
                id: id.clone(),
                name: format!("Other {}", i),
                description: "Related tooling".to_string(),
                security_status: "approved".to_string(),
                ..Default::default()
            });
            cache.insert(id, vec![0.5, 0.5, 0.0]);
        }

        let cal = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let cal_res = cal
            .search("database", &candidates, &cache, "antigravity", 5)
            .unwrap();
        assert!(!cal_res.fallback_used);
        assert_eq!(cal_res.ranked[0].skill.id, "s_sem");

        let rrf = HybridRetrievalBackend {
            mode: RetrievalMode::HybridRrf {
                neural_weight: 0.65,
                rrf_k: 60.0,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let rrf_res = rrf
            .search("database", &candidates, &cache, "antigravity", 5)
            .unwrap();
        assert!(!rrf_res.fallback_used);
        assert_eq!(rrf_res.ranked[0].skill.id, "s_sem");
    }

    struct FailingNeuralProvider;
    impl EmbeddingProvider for FailingNeuralProvider {
        fn model_id(&self) -> &str {
            "failing-mock"
        }
        fn dimensions(&self) -> usize {
            3
        }
        fn embed_batch(&self, _texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
            Err(EmbeddingError::InferenceFailed(
                "runtime unavailable".to_string(),
            ))
        }
    }

    fn make_skill(id: &str, name: &str, desc: &str, verified: bool) -> SkillMetadata {
        SkillMetadata {
            id: id.to_string(),
            name: name.to_string(),
            description: desc.to_string(),
            security_status: "approved".to_string(),
            verified,
            ..Default::default()
        }
    }

    #[test]
    fn test_v06_1_strong_in_domain_positive_query() {
        let s1 = make_skill(
            "postgres-tuning",
            "Postgres Query Optimization",
            "Optimize SQL query latency and B-tree indexes",
            true,
        );
        let s2 = make_skill("css-grid", "CSS Grid", "Frontend layout utilities", true);
        let mut cache = HashMap::new();
        cache.insert("postgres-tuning".to_string(), vec![0.88, 0.47, 0.0]);
        cache.insert("css-grid".to_string(), vec![0.10, 0.99, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "postgres query optimization",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(!res.abstained);
        assert_eq!(res.confidence_band, ConfidenceBand::High);
        assert!(res.abstention_reason.is_none());
        assert_eq!(res.ranked[0].skill.id, "postgres-tuning");
        assert!(res.top_confidence >= 0.65);
    }

    #[test]
    fn test_v06_2_weak_in_domain_positive_query() {
        // Weakest tune-positive raw_sem (~0.472) with no lexical match -> Medium band, not abstained
        let s1 = make_skill("sql-plan", "SQL Planner", "Execution plan inspection", true);
        let mut cache = HashMap::new();
        cache.insert("sql-plan".to_string(), vec![0.475, 0.88, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search("database latency", &[s1], &cache, "antigravity", 5)
            .unwrap();
        assert!(!res.abstained);
        assert_eq!(res.confidence_band, ConfidenceBand::Medium);
        assert!(res.abstention_reason.is_none());
        assert_eq!(res.ranked.len(), 1);
    }

    #[test]
    fn test_v06_3_clearly_out_of_domain_negative_query() {
        let s1 = make_skill("varlock", "Varlock", "Environment secret validation", true);
        let s2 = make_skill("waf-setup", "WAF Setup", "Web application firewall", true);
        let mut cache = HashMap::new();
        cache.insert("varlock".to_string(), vec![0.22, 0.97, 0.0]);
        cache.insert("waf-setup".to_string(), vec![0.18, 0.98, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "beekeeping varroa mite oxalic acid vaporization dosage",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(res.abstained);
        assert_eq!(res.confidence_band, ConfidenceBand::Insufficient);
        assert!(res.ranked.is_empty());
        assert!(res.top_confidence < 0.42);
        assert!(res.abstention_reason.is_some());
    }

    #[test]
    fn test_v06_4_semantically_similar_but_irrelevant_query() {
        // Reproduces Issue #8 negative range (raw_sem = 0.365, verified=true, compat=1.0)
        // Previously min-max normalized to 1.0 -> 0.7525..0.9473; now abstains.
        let mut s1 = make_skill("glasser", "Glasser", "UI frosted glass effects", true);
        s1.supported_agents = Some(vec!["antigravity".to_string()]);
        let s2 = make_skill("other", "Other", "Unrelated CLI tool", true);
        let mut cache = HashMap::new();
        cache.insert("glasser".to_string(), vec![0.365, 0.93, 0.0]);
        cache.insert("other".to_string(), vec![0.10, 0.99, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "medieval stained lead came soldering restoration",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(res.abstained);
        assert_eq!(res.confidence_band, ConfidenceBand::Low);
        assert!(res.ranked.is_empty());
        assert!(res.top_confidence < 0.42);
    }

    #[test]
    fn test_v06_5_lexical_overlap_with_incorrect_intent() {
        // Single accidental keyword "string" in a 7-word music query
        let s1 = make_skill(
            "string-utils",
            "String Utils",
            "Format text and parse string tokens",
            true,
        );
        let s2 = make_skill("auth", "Auth", "OAuth token verification", true);
        let mut cache = HashMap::new();
        cache.insert("string-utils".to_string(), vec![0.15, 0.98, 0.0]);
        cache.insert("auth".to_string(), vec![0.10, 0.99, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "cello bow rosin application and string tension",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(res.abstained);
        assert!(res.ranked.is_empty());
        assert!(res.top_confidence < 0.42);
    }

    #[test]
    fn test_v06_6_conflicting_lexical_and_semantic_evidence() {
        let s1 = make_skill("glass-theme", "Glass", "Glassmorphism card theme", true);
        let s2 = make_skill("db", "Database", "SQL migrations", true);
        let mut cache = HashMap::new();
        cache.insert("glass-theme".to_string(), vec![0.12, 0.99, 0.0]);
        cache.insert("db".to_string(), vec![0.05, 0.99, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "stained glass window cathedral medieval restoration",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(res.abstained);
        assert!(res
            .abstention_reason
            .as_deref()
            .unwrap_or("")
            .contains("Conflicting lexical and semantic evidence"));
    }

    #[test]
    fn test_v06_7_empty_or_malformed_query() {
        let s1 = make_skill("s1", "Skill", "Desc", true);
        let cache = HashMap::new();
        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::LexicalOnly,
            neural_provider: None,
        };
        for q in ["", "   ", "!!! ??? ---"] {
            let res = backend
                .search(q, std::slice::from_ref(&s1), &cache, "antigravity", 5)
                .unwrap();
            assert!(res.abstained, "query {:?} should abstain", q);
            assert_eq!(res.confidence_band, ConfidenceBand::Insufficient);
            assert!(res.ranked.is_empty());
            assert!(res.abstention_reason.is_some());
        }
    }

    #[test]
    fn test_v06_8_empty_catalogue() {
        let cache = HashMap::new();
        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search("postgres tuning", &[], &cache, "antigravity", 5)
            .unwrap();
        assert!(res.abstained);
        assert_eq!(res.confidence_band, ConfidenceBand::Insufficient);
        assert!(res.ranked.is_empty());
        assert_eq!(
            res.abstention_reason.as_deref(),
            Some("Empty skill catalogue; no candidates available")
        );
    }

    #[test]
    fn test_v06_9_neural_model_unavailable_fallback() {
        let s1 = make_skill("s1", "Postgres", "Database tuning", true);
        let s2 = make_skill("s2", "Unrelated", "Graphics", true);
        let cache = HashMap::new();
        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&FailingNeuralProvider),
        };
        let res = backend
            .search("beekeeping varroa", &[s1, s2], &cache, "antigravity", 5)
            .unwrap();
        assert!(res.fallback_used);
        assert!(res.fallback_reason.is_some());
        assert!(res.abstained);
        assert!(res.ranked.is_empty());
    }

    #[test]
    fn test_v06_10_bm25_fallback_abstains_on_no_match_and_accepts_strong_match() {
        let s1 = make_skill(
            "postgres-tuning",
            "Postgres Tuning",
            "Postgres query latency optimization",
            true,
        );
        let s2 = make_skill("docker", "Docker", "Container runtime", true);
        let s3 = make_skill("k8s", "Kubernetes", "Pod orchestration", true);
        let cache = HashMap::new();
        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: None,
        };

        let neg = backend
            .search(
                "sourdough bread fermentation",
                &[s1.clone(), s2.clone(), s3.clone()],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(neg.fallback_used);
        assert!(neg.abstained);
        assert!(neg.ranked.is_empty());

        let pos = backend
            .search(
                "postgres query latency",
                &[s1, s2, s3],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(pos.fallback_used);
        assert!(!pos.abstained);
        assert_eq!(pos.ranked[0].skill.id, "postgres-tuning");
    }

    #[test]
    fn test_v06_11_low_score_margin_candidates() {
        let s1 = make_skill("alpha", "Alpha Tool", "Query analyzer", true);
        let s2 = make_skill("beta", "Beta Tool", "Query analyzer", true);
        let mut cache = HashMap::new();
        cache.insert("alpha".to_string(), vec![0.7501, 0.661, 0.0]);
        cache.insert("beta".to_string(), vec![0.7500, 0.661, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search("query analyzer", &[s1, s2], &cache, "antigravity", 5)
            .unwrap();
        assert!(!res.abstained);
        assert_eq!(res.ranked.len(), 2);
        assert_eq!(res.ranked[0].skill.id, "alpha");
    }

    #[test]
    fn test_v06_12_stable_deterministic_ranking() {
        let s1 = make_skill("a", "SQL", "Database query", true);
        let s2 = make_skill("b", "SQL", "Database query", true);
        let mut cache = HashMap::new();
        cache.insert("a".to_string(), vec![0.8, 0.6, 0.0]);
        cache.insert("b".to_string(), vec![0.8, 0.6, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let r1 = backend
            .search(
                "sql query",
                &[s1.clone(), s2.clone()],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        let r2 = backend
            .search("sql query", &[s1, s2], &cache, "antigravity", 5)
            .unwrap();
        assert_eq!(r1.ranked[0].skill.id, r2.ranked[0].skill.id);
        assert_eq!(r1.top_confidence, r2.top_confidence);
        assert_eq!(r1.confidence_band, r2.confidence_band);
    }

    #[test]
    fn test_v06_13_confidence_boundary_behavior() {
        let cfg = ConfidenceConfig::default();
        assert_eq!(cfg.band_for(0.2499), ConfidenceBand::Insufficient);
        assert_eq!(cfg.band_for(0.25), ConfidenceBand::Low);
        assert_eq!(cfg.band_for(0.4199), ConfidenceBand::Low);
        assert_eq!(cfg.band_for(0.42), ConfidenceBand::Medium);
        assert_eq!(cfg.band_for(0.6499), ConfidenceBand::Medium);
        assert_eq!(cfg.band_for(0.65), ConfidenceBand::High);
    }

    #[test]
    fn test_v06_14_explicit_abstention_reason_invariant() {
        let s1 = make_skill("s1", "Rust", "Systems programming", true);
        let mut cache = HashMap::new();
        cache.insert("s1".to_string(), vec![0.20, 0.98, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let neg = backend
            .search("beekeeping", &[s1], &cache, "antigravity", 5)
            .unwrap();
        assert!(neg.abstained);
        assert!(neg.abstention_reason.is_some());
    }

    #[test]
    fn test_v06_15_low_confidence_top1_abstains_even_when_lower_candidate_exceeds_threshold() {
        // Highest-relevance candidate (s_top) has verified=true, compat=1.0, and norm_bm25=1.0
        // (matching 1 of 4 query terms), giving relevance_score=1.0 in LexicalOnly while
        // confidence_score < 0.42. A lower-ranked candidate (s_lower) has higher confidence (>= 0.42)
        // via a stronger semantic/lexical profile in HybridLexicalAndNeural.
        // Under the candidate-level abstention policy, rank-1 failing (< 0.42) must abstain
        // and must NOT return s_top or silently promote s_lower.
        let mut s_top = make_skill(
            "a-top",
            "Alpha",
            "Generic alpha helper for single token match",
            true,
        );
        s_top.supported_agents = Some(vec!["antigravity".to_string()]);
        let mut s_lower = make_skill(
            "b-lower",
            "Beta",
            "Unrelated description without query tokens",
            false,
        );
        s_lower.supported_agents = Some(vec!["codex".to_string()]); // compat = 0.1

        let mut cache = HashMap::new();
        // s_top: raw_sem = 0.35, norm_bm25 = 1.0 -> relevance = 0.35 + 0.35*0.35 = 0.4725 -> score = 0.65*0.4725 + 0.15 + 0.20 = 0.6571
        // abs_conf(s_top) = 0.35 + 0.15 * abs_lex * 0.65 < 0.42
        cache.insert("a-top".to_string(), vec![0.35, 0.9367, 0.0]);
        // s_lower: raw_sem = 0.45, norm_bm25 = 0.0 -> relevance = 0.35*0.45 = 0.1575 -> score = 0.65*0.1575 + 0.05 + 0.02 = 0.1724
        // abs_conf(s_lower) = 0.45 >= 0.42
        cache.insert("b-lower".to_string(), vec![0.45, 0.8930, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridLexicalAndNeural {
                neural_weight: 0.35,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "alpha beta gamma delta epsilon",
                &[s_top, s_lower],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(res.abstained, "must abstain when rank-1 confidence < 0.42");
        assert!(res.ranked.is_empty());
        assert!(res.top_confidence < 0.42);
        assert_eq!(res.confidence_band, ConfidenceBand::Low);
        assert!(res.abstention_reason.is_some());
    }

    #[test]
    fn test_v06_16_tail_low_confidence_candidates_filtered_when_top1_passes() {
        let s1 = make_skill("s1", "Postgres", "Postgres query optimization", true);
        let s2 = make_skill("s2", "Unrelated", "Graphics shader", true);
        let mut cache = HashMap::new();
        cache.insert("s1".to_string(), vec![0.85, 0.526, 0.0]);
        cache.insert("s2".to_string(), vec![0.15, 0.988, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridCalibrated {
                neural_weight: 0.65,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "postgres query optimization",
                &[s1, s2],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(!res.abstained);
        assert_eq!(res.ranked.len(), 1);
        assert_eq!(res.ranked[0].skill.id, "s1");
        assert!(res.ranked.iter().all(|r| r.confidence_score >= 0.42));
    }

    #[test]
    fn test_v06_17_nan_params_limit_zero_empty_agents_and_dedup() {
        let mut s1 = make_skill(
            "dup",
            "Postgres Tuning",
            "Postgres query optimization",
            true,
        );
        s1.supported_agents = Some(vec![]);
        let mut cache = HashMap::new();
        cache.insert("dup".to_string(), vec![0.85, 0.526, 0.0]);

        let backend = HybridRetrievalBackend {
            mode: RetrievalMode::HybridRrf {
                neural_weight: f32::NAN,
                rrf_k: f32::INFINITY,
            },
            neural_provider: Some(&MockNeuralProvider),
        };
        let res = backend
            .search(
                "postgres query optimization",
                &[s1.clone(), s1.clone()],
                &cache,
                "antigravity",
                5,
            )
            .unwrap();
        assert!(!res.abstained);
        assert_eq!(res.ranked.len(), 1);
        assert!(res.ranked[0].relevance_score.is_finite());
        assert_eq!(res.ranked[0].compatibility_result, "LIMITED");

        let zero_limit = backend
            .search("postgres", &[s1], &cache, "antigravity", 0)
            .unwrap();
        assert!(zero_limit.abstained);
        assert!(zero_limit.ranked.is_empty());
        assert!(zero_limit.abstention_reason.is_some());
    }
}
