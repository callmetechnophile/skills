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

        let (semantic_scores, semantic_weight) = match self.mode {
            RetrievalMode::LexicalOnly => (vec![0.0f32; candidates.len()], 0.0f32),
            RetrievalMode::HybridLexicalAndNgram => {
                mode_used = "hybrid-bm25-ngram".to_string();
                let ngram = EmbeddingMatcher;
                let sims = ngram.compute_similarity(candidates, query);
                (sims.into_iter().map(|(_, s)| s).collect(), 0.4f32)
            }
            RetrievalMode::HybridLexicalAndNeural { neural_weight } => {
                let w = neural_weight.clamp(0.0, 1.0);
                if let Some(provider) = self.neural_provider {
                    match provider.embed_one(query) {
                        Ok(q_vec) => {
                            mode_used = format!("hybrid-bm25-neural({})", provider.model_id());
                            let mut sims = Vec::with_capacity(candidates.len());
                            for sk in candidates {
                                if let Some(doc_vec) = cached_embeddings.get(&sk.id) {
                                    sims.push(cosine_similarity_unit(&q_vec, doc_vec).max(0.0));
                                } else {
                                    sims.push(0.0);
                                }
                            }
                            (sims, w)
                        }
                        Err(e) => {
                            fallback_used = true;
                            fallback_reason = Some(format!(
                                "Neural inference unavailable ({}); fell back to deterministic BM25",
                                e
                            ));
                            (vec![0.0f32; candidates.len()], 0.0f32)
                        }
                    }
                } else {
                    fallback_used = true;
                    fallback_reason = Some(
                        "No neural EmbeddingProvider configured; fell back to deterministic BM25"
                            .to_string(),
                    );
                    (vec![0.0f32; candidates.len()], 0.0f32)
                }
            }
        };

        let mut ranked = Vec::with_capacity(candidates.len());
        let agent_lower = target_agent.to_lowercase();
        for ((sk, raw_bm25), raw_sem) in candidates.iter().zip(bm25_scores).zip(semantic_scores) {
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
            let relevance = norm_bm25 * (1.0 - semantic_weight) + raw_sem * semantic_weight;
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
}
