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

#[derive(Debug, Clone)]
pub struct RetrievalResponse {
    pub ranked: Vec<RankedSkill>,
    pub mode_used: String,
    pub fallback_used: bool,
    pub fallback_reason: Option<String>,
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
        if candidates.is_empty() || query.trim().is_empty() {
            return Ok(RetrievalResponse {
                ranked: vec![],
                mode_used: "empty".to_string(),
                fallback_used: false,
                fallback_reason: None,
            });
        }

        let lexical = LexicalMatcher::default();
        let bm25_scores = lexical.compute_bm25_scores(candidates, query);
        let max_bm25 = bm25_scores.iter().copied().fold(1.0_f32, f32::max);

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
                let w = neural_weight.clamp(0.0, 1.0);
                let (is_rrf, k, is_cal) = match self.mode {
                    RetrievalMode::HybridRrf { rrf_k, .. } => (true, rrf_k.max(1.0), false),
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

        // Precompute deterministic ranks for RRF and min/max for calibrated fusion when active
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

        let (min_sem, sem_span) = if use_calibrated && !fallback_used && !semantic_scores.is_empty()
        {
            let min_s = semantic_scores
                .iter()
                .copied()
                .fold(f32::INFINITY, f32::min);
            let max_s = semantic_scores
                .iter()
                .copied()
                .fold(f32::NEG_INFINITY, f32::max);
            (min_s, (max_s - min_s).max(1e-6))
        } else {
            (0.0, 1.0)
        };

        let mut ranked = Vec::with_capacity(candidates.len());
        let agent_lower = target_agent.to_lowercase();
        for (idx, ((sk, raw_bm25), raw_sem)) in candidates
            .iter()
            .zip(bm25_scores)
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
                let cal_sem = ((raw_sem - min_sem) / sem_span).clamp(0.0, 1.0);
                norm_bm25 * (1.0 - semantic_weight) + cal_sem * semantic_weight
            } else {
                norm_bm25 * (1.0 - semantic_weight) + raw_sem * semantic_weight
            };
            let score =
                (relevance * 0.65) + (if sk.verified { 0.15 } else { 0.05 }) + (compat * 0.20);

            ranked.push(RankedSkill {
                skill: sk.clone(),
                relevance_score: (score * 10000.0).round() / 10000.0,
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
        ranked.truncate(limit);

        Ok(RetrievalResponse {
            ranked,
            mode_used,
            fallback_used,
            fallback_reason,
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
}
