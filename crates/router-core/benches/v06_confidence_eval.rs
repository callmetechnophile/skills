use serde::{Deserialize, Serialize};
use skill_ranking::{HybridRetrievalBackend, RetrievalBackend, RetrievalMode};
use skill_registry::{LocalRegistry, SkillMetadata};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

#[derive(Debug, Deserialize)]
struct QueryDataset {
    schema_version: String,
    dataset_type: String,
    review_status: String,
    queries: Vec<QueryEntry>,
}

#[derive(Debug, Deserialize)]
struct QueryEntry {
    id: String,
    split: String,
    #[allow(dead_code)]
    domain: String,
    #[allow(dead_code)]
    formulation: String,
    query: String,
    relevant: HashMap<String, u32>,
}

#[derive(Debug, Serialize)]
struct V06ModeSummary {
    mode: String,
    query_count: usize,
    positive_query_count: usize,
    negative_query_count: usize,
    mrr_at_10: f64,
    recall_at_10: f64,
    precision_at_10: f64,
    ndcg_at_10: f64,
    negative_abstention_rate: f64,
    negative_false_positive_rate: f64,
    positive_false_abstention_rate: f64,
    pos_top1_confidence_min: f64,
    pos_top1_confidence_median: f64,
    pos_top1_confidence_max: f64,
    neg_top1_confidence_min: f64,
    neg_top1_confidence_max: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
}

#[derive(Debug, Serialize)]
struct V06SplitReport {
    split: String,
    modes: Vec<V06ModeSummary>,
}

#[derive(Debug, Serialize)]
struct V06EvalReport {
    schema_version: String,
    dataset_path: String,
    dataset_schema_version: String,
    dataset_type: String,
    review_status: String,
    corpus_size: usize,
    splits: Vec<V06SplitReport>,
}

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or(manifest_dir)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn eval_metrics(ranked_ids: &[String], relevant: &HashMap<String, u32>) -> (f64, f64, f64, f64) {
    let pos_rel_count = relevant.values().filter(|&&r| r > 0).count();
    if pos_rel_count == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut mrr = 0.0;
    let mut hits = 0usize;
    let mut dcg = 0.0;
    let top_k = ranked_ids.iter().take(10).collect::<Vec<_>>();
    for (idx, id) in top_k.iter().enumerate() {
        if let Some(&rel) = relevant.get(id.as_str()) {
            if rel > 0 {
                if mrr == 0.0 {
                    mrr = 1.0 / (idx as f64 + 1.0);
                }
                hits += 1;
                let gain = (1u32 << rel) as f64 - 1.0;
                dcg += gain / ((idx as f64 + 2.0).log2());
            }
        }
    }
    let recall = hits as f64 / pos_rel_count as f64;
    let precision = if top_k.is_empty() {
        0.0
    } else {
        hits as f64 / 10.0
    };
    let mut ideal_rels: Vec<u32> = relevant.values().copied().filter(|&r| r > 0).collect();
    ideal_rels.sort_unstable_by(|a, b| b.cmp(a));
    let mut idcg = 0.0;
    for (idx, &rel) in ideal_rels.iter().take(10).enumerate() {
        let gain = (1u32 << rel) as f64 - 1.0;
        idcg += gain / ((idx as f64 + 2.0).log2());
    }
    let ndcg = if idcg > 0.0 { dcg / idcg } else { 0.0 };
    (mrr, recall, precision, ndcg)
}

fn evaluate_split(
    split_name: &str,
    queries: &[&QueryEntry],
    candidates: &[SkillMetadata],
) -> Result<V06SplitReport, String> {
    let modes = vec![
        ("bm25", RetrievalMode::LexicalOnly),
        ("3gram", RetrievalMode::HybridLexicalAndNgram),
    ];
    let empty_cache: HashMap<String, Vec<f32>> = HashMap::new();
    let mut out_modes = Vec::with_capacity(modes.len());

    for (label, mode) in modes {
        let backend = HybridRetrievalBackend {
            mode,
            neural_provider: None,
        };
        let mut lats = Vec::with_capacity(queries.len());
        let mut mrrs = Vec::new();
        let mut recs = Vec::new();
        let mut precs = Vec::new();
        let mut ndcgs = Vec::new();
        let mut pos_confs = Vec::new();
        let mut neg_confs = Vec::new();
        let mut pos_abstained = 0usize;
        let mut neg_abstained = 0usize;
        let mut pos_count = 0usize;
        let mut neg_count = 0usize;

        for q in queries {
            let t0 = Instant::now();
            let resp = backend
                .search(&q.query, candidates, &empty_cache, "antigravity", 10)
                .map_err(|e| format!("search failed on {}: {}", q.id, e))?;
            lats.push(t0.elapsed().as_secs_f64() * 1000.0);

            let is_neg = !q.relevant.values().any(|&r| r > 0);
            if is_neg {
                neg_count += 1;
                neg_confs.push(f64::from(resp.top_confidence));
                if resp.abstained {
                    neg_abstained += 1;
                }
            } else {
                pos_count += 1;
                pos_confs.push(f64::from(resp.top_confidence));
                if resp.abstained {
                    pos_abstained += 1;
                }
                let ids: Vec<String> = resp.ranked.iter().map(|r| r.skill.id.clone()).collect();
                let (m, r, p, n) = eval_metrics(&ids, &q.relevant);
                mrrs.push(m);
                recs.push(r);
                precs.push(p);
                ndcgs.push(n);
            }
        }

        lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        pos_confs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        neg_confs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let mean = |v: &[f64]| -> f64 {
            if v.is_empty() {
                0.0
            } else {
                v.iter().sum::<f64>() / v.len() as f64
            }
        };
        let neg_abs_rate = if neg_count > 0 {
            neg_abstained as f64 / neg_count as f64
        } else {
            0.0
        };
        let pos_fa_rate = if pos_count > 0 {
            pos_abstained as f64 / pos_count as f64
        } else {
            0.0
        };

        out_modes.push(V06ModeSummary {
            mode: label.to_string(),
            query_count: queries.len(),
            positive_query_count: pos_count,
            negative_query_count: neg_count,
            mrr_at_10: mean(&mrrs),
            recall_at_10: mean(&recs),
            precision_at_10: mean(&precs),
            ndcg_at_10: mean(&ndcgs),
            negative_abstention_rate: neg_abs_rate,
            negative_false_positive_rate: 1.0 - neg_abs_rate,
            positive_false_abstention_rate: pos_fa_rate,
            pos_top1_confidence_min: *pos_confs.first().unwrap_or(&0.0),
            pos_top1_confidence_median: percentile(&pos_confs, 0.5),
            pos_top1_confidence_max: *pos_confs.last().unwrap_or(&0.0),
            neg_top1_confidence_min: *neg_confs.first().unwrap_or(&0.0),
            neg_top1_confidence_max: *neg_confs.last().unwrap_or(&0.0),
            p50_ms: percentile(&lats, 0.50),
            p95_ms: percentile(&lats, 0.95),
            p99_ms: percentile(&lats, 0.99),
        });
    }

    Ok(V06SplitReport {
        split: split_name.to_string(),
        modes: out_modes,
    })
}

fn main() -> ExitCode {
    let root = repo_root();
    let ds_path = root.join("benchmarks/v0.5/real_queries_v3.json");
    let ds_raw = match fs::read_to_string(&ds_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read dataset {}: {}", ds_path.display(), e);
            return ExitCode::from(1);
        }
    };
    let ds: QueryDataset = match serde_json::from_str(&ds_raw) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to parse dataset: {}", e);
            return ExitCode::from(1);
        }
    };
    let mut skills = LocalRegistry::new(&root).get_all_skills();
    skills.sort_by(|a, b| a.id.cmp(&b.id));

    let tune_q: Vec<&QueryEntry> = ds.queries.iter().filter(|q| q.split == "tune").collect();
    let eval_q: Vec<&QueryEntry> = ds.queries.iter().filter(|q| q.split == "eval").collect();

    let tune_rep = match evaluate_split("tune", &tune_q, &skills) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tune eval failed: {}", e);
            return ExitCode::from(1);
        }
    };
    let eval_rep = match evaluate_split("eval", &eval_q, &skills) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("eval eval failed: {}", e);
            return ExitCode::from(1);
        }
    };

    let report = V06EvalReport {
        schema_version: "1.0".to_string(),
        dataset_path: "benchmarks/v0.5/real_queries_v3.json".to_string(),
        dataset_schema_version: ds.schema_version,
        dataset_type: ds.dataset_type,
        review_status: ds.review_status,
        corpus_size: skills.len(),
        splits: vec![tune_rep, eval_rep],
    };

    let json = serde_json::to_string_pretty(&report).unwrap();
    println!("{}", json);
    ExitCode::SUCCESS
}
