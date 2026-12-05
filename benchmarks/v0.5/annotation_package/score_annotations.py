#!/usr/bin/env python3
"""Compute inter-annotator agreement (raw, Cohen's kappa, Krippendorff's alpha) and export adjudicated V0.5 dataset."""

import argparse
import csv
import hashlib
import json
from pathlib import Path

VALID_GRADES = {0, 1, 2}


def load_grades(csv_path: Path) -> dict[tuple[str, str], int]:
    grades: dict[tuple[str, str], int] = {}
    with csv_path.open("r", encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            raw = (row.get("grade") or "").strip()
            if raw == "":
                continue
            g = int(raw)
            if g not in VALID_GRADES:
                raise ValueError(f"Invalid grade {g!r} in {csv_path} for ({row['query_id']}, {row['skill_id']})")
            grades[(row["query_id"], row["skill_id"])] = g
    return grades


def cohens_kappa(pairs: list[tuple[int, int]], weighted: bool = False) -> float:
    n = len(pairs)
    if n == 0:
        return 0.0
    cats = [0, 1, 2]
    k = len(cats)
    mat = [[0] * k for _ in range(k)]
    for a, b in pairs:
        mat[a][b] += 1

    row_sums = [sum(mat[i]) for i in range(k)]
    col_sums = [sum(mat[i][j] for i in range(k)) for j in range(k)]

    obs = 0.0
    exp = 0.0
    for i in range(k):
        for j in range(k):
            w = ((i - j) ** 2) / ((k - 1) ** 2) if weighted else (0.0 if i == j else 1.0)
            obs += w * (mat[i][j] / n)
            exp += w * ((row_sums[i] * col_sums[j]) / (n * n))
    if exp == 0.0:
        return 1.0 if obs == 0.0 else 0.0
    return 1.0 - (obs / exp)


def krippendorffs_alpha(units: list[list[int]], ordinal: bool = False) -> float:
    """Compute Krippendorff's alpha for nominal or ordinal grades {0,1,2}."""
    filtered = [u for u in units if len(u) >= 2]
    if not filtered:
        return 0.0
    total_vals = sum(len(u) for u in filtered)
    if total_vals < 2:
        return 0.0

    counts = {0: 0, 1: 0, 2: 0}
    for u in filtered:
        for v in u:
            counts[v] += 1

    def delta_sq(c: int, k: int) -> float:
        if c == k:
            return 0.0
        if not ordinal:
            return 1.0
        lo, hi = min(c, k), max(c, k)
        mid = sum(counts[g] for g in range(lo, hi + 1)) - (counts[lo] + counts[hi]) / 2.0
        return mid * mid

    do_num = 0.0
    for u in filtered:
        m_u = len(u)
        pair_sum = sum(delta_sq(a, b) for i, a in enumerate(u) for j, b in enumerate(u) if i != j)
        do_num += pair_sum / (m_u - 1)
    do = do_num / total_vals

    de_num = sum(counts[c] * counts[k] * delta_sq(c, k) for c in (0, 1, 2) for k in (0, 1, 2))
    de = de_num / (total_vals * (total_vals - 1))
    if de == 0.0:
        return 1.0 if do == 0.0 else 0.0
    return 1.0 - (do / de)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reviewer-a", type=Path, required=True)
    ap.add_argument("--reviewer-b", type=Path, required=True)
    ap.add_argument("--out-disagreements", type=Path, default=Path("disagreements.csv"))
    ap.add_argument("--adjudicated", type=Path, default=None)
    ap.add_argument("--source-dataset", type=Path, default=Path("benchmarks/v0.5/real_queries_v3.json"))
    ap.add_argument("--out-dataset", type=Path, default=None)
    args = ap.parse_args()

    ga = load_grades(args.reviewer_a)
    gb = load_grades(args.reviewer_b)
    all_keys = sorted(set(ga.keys()) | set(gb.keys()))
    both_keys = [k for k in all_keys if k in ga and k in gb]
    pairs = [(ga[k], gb[k]) for k in both_keys]
    units = [[v for v in (ga.get(k), gb.get(k)) if v is not None] for k in all_keys]

    raw_agree = sum(1 for a, b in pairs if a == b) / len(pairs) if pairs else 0.0
    kappa_unweighted = cohens_kappa(pairs, weighted=False)
    kappa_quadratic = cohens_kappa(pairs, weighted=True)
    alpha_nominal = krippendorffs_alpha(units, ordinal=False)
    alpha_ordinal = krippendorffs_alpha(units, ordinal=True)

    disagreements = [
        {"query_id": qid, "skill_id": sid, "grade_a": ga.get(k, ""), "grade_b": gb.get(k, ""), "adjudicated_grade": ""}
        for k in all_keys
        for qid, sid in [k]
        if ga.get(k) != gb.get(k)
    ]
    with args.out_disagreements.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=["query_id", "skill_id", "grade_a", "grade_b", "adjudicated_grade"])
        w.writeheader()
        w.writerows(disagreements)

    print(
        json.dumps(
            {
                "total_pairs": len(all_keys),
                "paired_count": len(pairs),
                "raw_agreement": round(raw_agree, 4),
                "cohens_kappa_unweighted": round(kappa_unweighted, 4),
                "cohens_kappa_quadratic": round(kappa_quadratic, 4),
                "krippendorffs_alpha_nominal": round(alpha_nominal, 4),
                "krippendorffs_alpha_ordinal": round(alpha_ordinal, 4),
                "disagreement_count": len(disagreements),
            },
            indent=2,
        )
    )

    if args.adjudicated and args.out_dataset:
        adj = load_grades(args.adjudicated)
        final_grades = {k: adj.get(k, ga[k]) for k in both_keys}
        ds = json.loads(args.source_dataset.read_text(encoding="utf-8-sig"))
        ds["review_status"] = "human-audited-v3"
        for q in ds["queries"]:
            qid = q["id"]
            rel = {sid: g for (q_k, sid), g in final_grades.items() if q_k == qid and g > 0}
            q["relevant"] = dict(sorted(rel.items()))
        out_text = json.dumps(ds, indent=4, ensure_ascii=False) + "\n"
        args.out_dataset.write_text(out_text, encoding="utf-8")
        sha = hashlib.sha256(out_text.encode("utf-8")).hexdigest()
        print(f"Wrote {args.out_dataset} (SHA-256: {sha})")


if __name__ == "__main__":
    main()
