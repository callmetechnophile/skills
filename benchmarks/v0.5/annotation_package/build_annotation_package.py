#!/usr/bin/env python3
"""Build a strictly blind, reproducible annotation package for V0.5-AC-08."""

import argparse
import csv
import hashlib
import json
import random
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

PACKAGE_VERSION = "1.3.0"
DEFAULT_SEED = 20261206
ROOT = Path(__file__).resolve().parents[3]
DATASET_PATH = ROOT / "benchmarks" / "v0.5" / "real_queries_v3.json"
EVAL_JSON_PATH = ROOT / "docs" / "release" / "v0.5" / "evidence" / "m3-retrieval-eval.json"
DEFAULT_OUT_DIR = Path(__file__).resolve().parent


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def current_git_commit() -> str:
    try:
        out = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        return out
    except Exception:
        return "unknown"


def load_skill_descriptions() -> dict[str, tuple[str, str]]:
    """Load (name, description) for skills under skills/community and skills/core."""
    catalog: dict[str, tuple[str, str]] = {}
    for bucket in ("community", "core"):
        base = ROOT / "skills" / bucket
        if not base.is_dir():
            continue
        for skill_dir in base.iterdir():
            if not skill_dir.is_dir():
                continue
            skill_md = skill_dir / "SKILL.md"
            name = skill_dir.name
            desc = ""
            if skill_md.is_file():
                text = skill_md.read_text(encoding="utf-8", errors="replace")
                m = re.match(r"^---\s*\n(.*?)\n---", text, re.S)
                if m:
                    fm = m.group(1)
                    nm = re.search(r"^name:\s*(.+)$", fm, re.M)
                    dm = re.search(r"^description:\s*(.+)$", fm, re.M)
                    if nm:
                        name = nm.group(1).strip().strip("\"'")
                    if dm:
                        desc = dm.group(1).strip().strip("\"'")
            catalog[skill_dir.name] = (name, desc)
    return catalog


def build_package(
    out_dir: Path = DEFAULT_OUT_DIR,
    seed: int = DEFAULT_SEED,
    dataset_path: Path = DATASET_PATH,
    eval_json_path: Path = EVAL_JSON_PATH,
) -> dict:
    reviewer_dir = out_dir / "reviewer"
    private_dir = out_dir / "private"
    reviewer_dir.mkdir(parents=True, exist_ok=True)
    private_dir.mkdir(parents=True, exist_ok=True)

    dataset_bytes = dataset_path.read_bytes()
    dataset_sha256 = hashlib.sha256(dataset_bytes).hexdigest()
    eval_sha256 = sha256_file(eval_json_path)

    dataset = json.loads(dataset_bytes.decode("utf-8-sig"))
    eval_data = json.loads(eval_json_path.read_text(encoding="utf-8-sig"))
    catalog = load_skill_descriptions()

    # Track exact provenance of every candidate per query
    prov_by_qid: dict[str, dict[str, set[str]]] = {}
    for q in dataset["queries"]:
        qid = q["id"]
        prov_by_qid[qid] = {sid: {"provisional_relevant_pool"} for sid in q.get("relevant", {}).keys()}
    for split in eval_data["splits"]:
        for pq in split.get("per_query", []):
            qid = pq["id"]
            mode = pq["mode"]
            if qid not in prov_by_qid:
                continue
            for sid in pq.get("top3_ids", []):
                prov_by_qid[qid].setdefault(sid, set()).add(f"mode:{mode}:top3")

    rng = random.Random(seed)
    shuffled_queries = list(dataset["queries"])
    rng.shuffle(shuffled_queries)

    blinded_queries = []
    private_mapping = []
    rows_base = []

    for idx, q in enumerate(shuffled_queries, start=1):
        blind_qid = f"Q{idx:03d}"
        orig_qid = q["id"]
        cand_map = prov_by_qid.get(orig_qid, {})
        if not cand_map:
            raise ValueError(f"Query {orig_qid} has 0 candidates")
        cand_ids = sorted(cand_map.keys())
        if len(cand_ids) != len(set(cand_ids)):
            raise ValueError(f"Duplicate candidates detected for {orig_qid}")
        rng.shuffle(cand_ids)

        cands = []
        cand_prov = {}
        for cid in cand_ids:
            sname, sdesc = catalog.get(cid, (cid, ""))
            cands.append({"skill_id": cid, "name": sname, "description": sdesc})
            cand_prov[cid] = sorted(cand_map[cid])
            rows_base.append(
                {
                    "blind_query_id": blind_qid,
                    "query": q["query"],
                    "skill_id": cid,
                    "skill_name": sname,
                    "skill_description": sdesc,
                }
            )

        blinded_queries.append({"blind_query_id": blind_qid, "query": q["query"], "candidates": cands})
        private_mapping.append(
            {
                "blind_query_id": blind_qid,
                "original_query_id": orig_qid,
                "split": q["split"],
                "domain": q["domain"],
                "formulation": q["formulation"],
                "candidate_count": len(cand_ids),
                "candidate_provenance": cand_prov,
                "ground_truth_relevant": q.get("relevant", {}),
            }
        )

    # Strictly blind reviewer-facing JSON: no shuffle_seed, no split, no domain, no labels
    package = {
        "package_version": PACKAGE_VERSION,
        "rubric": {
            "0": "irrelevant",
            "1": "partially relevant",
            "2": "strongly relevant",
        },
        "query_count": len(blinded_queries),
        "total_candidate_pairs": len(rows_base),
        "queries": blinded_queries,
    }
    blind_json = reviewer_dir / "blinded_candidates.json"
    blind_json.write_text(json.dumps(package, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    fieldnames = [
        "blind_query_id",
        "query",
        "skill_id",
        "skill_name",
        "skill_description",
        "reviewer_id",
        "grade",
        "notes",
    ]
    tpl_paths = []
    for reviewer_id, tpl_name in (
        ("reviewer_a", "reviewer_a_template.csv"),
        ("reviewer_b", "reviewer_b_template.csv"),
        ("reviewer_single", "single_reviewer_template.csv"),
    ):
        tpl_path = reviewer_dir / tpl_name
        with tpl_path.open("w", newline="", encoding="utf-8") as f:
            writer = csv.DictWriter(f, fieldnames=fieldnames)
            writer.writeheader()
            for r in rows_base:
                writer.writerow({**r, "reviewer_id": reviewer_id, "grade": "", "notes": ""})
        tpl_paths.append(tpl_path)

    mapping_path = private_dir / "reconciliation_mapping.json"
    mapping_path.write_text(
        json.dumps(
            {
                "package_version": PACKAGE_VERSION,
                "source_dataset": "benchmarks/v0.5/real_queries_v3.json",
                "source_dataset_sha256": dataset_sha256,
                "evaluation_evidence": "docs/release/v0.5/evidence/m3-retrieval-eval.json",
                "evaluation_evidence_sha256": eval_sha256,
                "mappings": private_mapping,
            },
            indent=2,
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )

    tune_count = sum(1 for q in dataset["queries"] if q["split"] == "tune")
    eval_qs = [q for q in dataset["queries"] if q["split"] == "eval"]
    eval_pos = sum(1 for q in eval_qs if any(v > 0 for v in q.get("relevant", {}).values()))
    eval_neg = len(eval_qs) - eval_pos

    artifacts = [
        "reviewer/blinded_candidates.json",
        "reviewer/reviewer_a_template.csv",
        "reviewer/reviewer_b_template.csv",
        "reviewer/single_reviewer_template.csv",
        "private/reconciliation_mapping.json",
    ]
    for doc_name in ("ANNOTATOR_INSTRUCTIONS.md", "README.md"):
        if (out_dir / doc_name).is_file():
            artifacts.append(doc_name)

    manifest = {
        "package_version": PACKAGE_VERSION,
        "builder_version": PACKAGE_VERSION,
        "git_commit": current_git_commit(),
        "generated_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "source_dataset": "benchmarks/v0.5/real_queries_v3.json",
        "source_dataset_sha256": dataset_sha256,
        "evaluation_evidence": "docs/release/v0.5/evidence/m3-retrieval-eval.json",
        "evaluation_evidence_sha256": eval_sha256,
        "shuffle_seed": seed,
        "candidate_coverage_policy": (
            "union(provisional_relevant_pool, top3_ids across all 9 modes in m3-retrieval-eval.json); "
            "m3-retrieval-eval.json records top3_ids rather than top10_ids"
        ),
        "dataset_counts": {
            "total": len(dataset["queries"]),
            "tune": tune_count,
            "eval": len(eval_qs),
            "eval_positive": eval_pos,
            "eval_negative": eval_neg,
        },
        "total_candidate_pairs": len(rows_base),
        "generated_artifacts": artifacts,
        "files_sha256": {rel: sha256_file(out_dir / rel) for rel in artifacts},
    }
    (out_dir / "MANIFEST.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    ap.add_argument("--seed", type=int, default=DEFAULT_SEED)
    args = ap.parse_args()
    manifest = build_package(out_dir=args.out_dir, seed=args.seed)
    print(
        f"Generated strict blind annotation package v{manifest['package_version']} "
        f"({manifest['dataset_counts']['total']} queries, {manifest['total_candidate_pairs']} pairs)"
    )


if __name__ == "__main__":
    main()
