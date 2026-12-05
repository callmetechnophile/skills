#!/usr/bin/env python3
"""Build a blinded, deterministically shuffled annotation package for V0.5-AC-08."""

import csv
import hashlib
import json
import random
import re
from pathlib import Path

SEED = 20261206
ROOT = Path(__file__).resolve().parents[3]
DATASET_PATH = ROOT / "benchmarks" / "v0.5" / "real_queries_v3.json"
EVAL_JSON_PATH = ROOT / "docs" / "release" / "v0.5" / "evidence" / "m3-retrieval-eval.json"
OUT_DIR = Path(__file__).resolve().parent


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


def main() -> None:
    dataset_bytes = DATASET_PATH.read_bytes()
    dataset_sha256 = hashlib.sha256(dataset_bytes).hexdigest()
    dataset = json.loads(dataset_bytes.decode("utf-8-sig"))
    eval_data = json.loads(EVAL_JSON_PATH.read_text(encoding="utf-8-sig"))
    catalog = load_skill_descriptions()

    # Collect unique candidate skill IDs per query across all retrieval modes (blinded)
    pool_by_qid: dict[str, set[str]] = {q["id"]: set(q.get("relevant", {}).keys()) for q in dataset["queries"]}
    for split in eval_data["splits"]:
        for pq in split.get("per_query", []):
            qid = pq["id"]
            if qid in pool_by_qid:
                pool_by_qid[qid].update(pq.get("top3_ids", []))

    rng = random.Random(SEED)
    blinded_queries = []
    rows = []

    for q in dataset["queries"]:
        qid = q["id"]
        cand_ids = sorted(pool_by_qid.get(qid, set()))
        rng.shuffle(cand_ids)
        cands = []
        for cid in cand_ids:
            sname, sdesc = catalog.get(cid, (cid, ""))
            cands.append({"skill_id": cid, "name": sname, "description": sdesc})
            rows.append(
                {
                    "query_id": qid,
                    "split": q["split"],
                    "query": q["query"],
                    "skill_id": cid,
                    "skill_name": sname,
                    "skill_description": sdesc,
                    "grade": "",
                    "notes": "",
                }
            )
        blinded_queries.append(
            {
                "id": qid,
                "split": q["split"],
                "domain": q["domain"],
                "query": q["query"],
                "candidates": cands,
            }
        )

    package = {
        "schema_version": "1.0",
        "source_dataset": "benchmarks/v0.5/real_queries_v3.json",
        "source_dataset_sha256": dataset_sha256,
        "shuffle_seed": SEED,
        "rubric": dataset["rubric"],
        "query_count": len(blinded_queries),
        "total_candidate_pairs": len(rows),
        "queries": blinded_queries,
    }
    (OUT_DIR / "blinded_candidates.json").write_text(
        json.dumps(package, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )

    fieldnames = [
        "query_id",
        "split",
        "query",
        "skill_id",
        "skill_name",
        "skill_description",
        "grade",
        "notes",
    ]
    for tpl_name in ("reviewer_a_template.csv", "reviewer_b_template.csv"):
        with (OUT_DIR / tpl_name).open("w", newline="", encoding="utf-8") as f:
            writer = csv.DictWriter(f, fieldnames=fieldnames)
            writer.writeheader()
            writer.writerows(rows)

    print(
        f"Generated blinded_candidates.json ({len(blinded_queries)} queries, "
        f"{len(rows)} candidate pairs, source SHA-256 {dataset_sha256})"
    )


if __name__ == "__main__":
    main()
