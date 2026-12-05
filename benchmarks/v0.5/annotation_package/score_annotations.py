#!/usr/bin/env python3
"""V0.5-AC-08 fail-closed validation, inter-annotator agreement, disagreement & adjudication pipeline."""

import argparse
import csv
import hashlib
import json
import random
import re
from datetime import datetime, timezone
from pathlib import Path

import validate_package

VALID_GRADES = {0, 1, 2}
EXPECTED_DATASET_SHA256 = "57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3"
UTC_ISO_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|\+00:00)$")


def normalize_utc_timestamp(ts: str) -> str:
    raw = (ts or "").strip()
    if not raw or not UTC_ISO_RE.match(raw):
        raise ValueError(f"Invalid UTC ISO 8601 timestamp (expected YYYY-MM-DDTHH:MM:SSZ): {ts!r}")
    parsed = datetime.fromisoformat(raw.replace("Z", "+00:00"))
    return parsed.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def validate_independence_record(ind_path: Path, rev_a: str, rev_b: str, require_verified: bool) -> dict:
    if not ind_path.is_file():
        raise FileNotFoundError(f"Missing reviewer independence record: {ind_path}")
    try:
        rec = json.loads(ind_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"Malformed reviewer independence record {ind_path}: {exc}") from exc

    verified = bool(rec.get("independence_verified") is True and rec.get("status") == "VERIFIED")
    if require_verified:
        if not verified:
            raise ValueError(
                f"Reviewer independence is not verified ({rec.get('status')}); "
                "cannot export human-audited dataset."
            )
        reviewers = rec.get("reviewers", [])
        by_id = {r.get("reviewer_id"): r for r in reviewers if isinstance(r, dict)}
        for rid in (rev_a, rev_b):
            entry = by_id.get(rid)
            if not entry:
                raise ValueError(f"Reviewer {rid!r} missing from independence record")
            for flag in (
                "conflict_of_interest_declared",
                "independent_grading_confirmed",
                "no_coordination_confirmed",
                "coordinator_verified",
            ):
                if entry.get(flag) is not True:
                    raise ValueError(f"Reviewer {rid!r} failed independence check: {flag} != true")
            normalize_utc_timestamp(entry.get("submitted_at_utc", ""))
            if not re.fullmatch(r"[0-9a-f]{64}", str(entry.get("submission_sha256", ""))):
                raise ValueError(f"Reviewer {rid!r} missing valid submission_sha256")
    return rec


def load_submission(csv_path: Path, expected_keys: set[tuple[str, str]]) -> tuple[str, dict[tuple[str, str], int]]:
    if not csv_path.is_file():
        raise FileNotFoundError(f"Submission not found: {csv_path}")
    grades: dict[tuple[str, str], int] = {}
    reviewer_ids: set[str] = set()
    with csv_path.open("r", encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        required_cols = {"blind_query_id", "skill_id", "reviewer_id", "grade"}
        if not reader.fieldnames or not required_cols.issubset(set(reader.fieldnames)):
            raise ValueError(f"Malformed CSV header in {csv_path}: {reader.fieldnames}")
        row_count = 0
        for row in reader:
            row_count += 1
            rid = (row.get("reviewer_id") or "").strip()
            if not rid:
                raise ValueError(f"Missing reviewer_id in {csv_path} at row {row_count}")
            reviewer_ids.add(rid)
            qid = (row.get("blind_query_id") or "").strip()
            sid = (row.get("skill_id") or "").strip()
            key = (qid, sid)
            if key in grades:
                raise ValueError(f"Duplicate (blind_query_id, skill_id) record in {csv_path}: {key}")
            raw = (row.get("grade") or "").strip()
            if raw == "":
                raise ValueError(f"Missing grade in {csv_path} for {key}")
            try:
                g = int(raw)
            except ValueError as exc:
                raise ValueError(f"Malformed non-integer grade {raw!r} in {csv_path} for {key}") from exc
            if g not in VALID_GRADES:
                raise ValueError(f"Invalid grade {g!r} (expected 0, 1, or 2) in {csv_path} for {key}")
            grades[key] = g
    if row_count == 0:
        raise ValueError(f"Empty submission CSV: {csv_path}")
    if len(reviewer_ids) != 1:
        raise ValueError(f"Expected exactly 1 pseudonymous reviewer_id in {csv_path}, found {sorted(reviewer_ids)}")
    if set(grades.keys()) != expected_keys:
        missing = len(expected_keys - set(grades.keys()))
        extra = len(set(grades.keys()) - expected_keys)
        raise ValueError(f"Coverage mismatch in {csv_path}: missing={missing}, unexpected={extra}")
    return next(iter(reviewer_ids)), grades


def cohens_kappa(pairs: list[tuple[int, int]], weighted: bool = False) -> float | None:
    """Return Cohen's kappa, or None if expected chance disagreement is zero (undefined)."""
    n = len(pairs)
    if n == 0:
        return None
    k = 3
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
        return None
    return 1.0 - (obs / exp)


def krippendorffs_alpha(units: list[list[int]], ordinal: bool = False) -> float | None:
    """Return Krippendorff's alpha, or None if expected disagreement D_e is zero (undefined)."""
    filtered = [u for u in units if len(u) >= 2]
    if not filtered:
        return None
    total_vals = sum(len(u) for u in filtered)
    if total_vals < 2:
        return None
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
        return None
    return 1.0 - (do / de)


def bootstrap_ci(pairs: list[tuple[int, int]], fn, n_boot: int = 500, seed: int = 20261206) -> list[float] | None:
    if not pairs:
        return None
    rng = random.Random(seed)
    n = len(pairs)
    vals = []
    for _ in range(n_boot):
        sample = [pairs[rng.randrange(n)] for _ in range(n)]
        v = fn(sample)
        if v is not None:
            vals.append(v)
    if len(vals) < n_boot // 2:
        return None
    vals.sort()
    lo = vals[int(0.025 * len(vals))]
    hi = vals[min(len(vals) - 1, int(0.975 * len(vals)))]
    return [round(lo, 4), round(hi, 4)]


def analyze(
    reviewer_a_csv: Path,
    reviewer_b_csv: Path,
    pkg_dir: Path,
    source_dataset: Path,
    out_dir: Path,
    adjudicated_csv: Path | None = None,
    out_dataset: Path | None = None,
    independence_record: Path | None = None,
    synthetic_fixture: bool = False,
) -> dict:
    # 1.1 Enforce package integrity BEFORE reading submissions
    manifest = validate_package.validate_package(pkg_dir, source_dataset=source_dataset)
    ds_sha = hashlib.sha256(source_dataset.read_bytes()).hexdigest()

    blind_doc = json.loads((pkg_dir / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"))
    expected_keys = {
        (q["blind_query_id"], c["skill_id"])
        for q in blind_doc["queries"]
        for c in q["candidates"]
    }
    mapping_doc = json.loads((pkg_dir / "private" / "reconciliation_mapping.json").read_text(encoding="utf-8"))
    by_blind = {m["blind_query_id"]: m for m in mapping_doc["mappings"]}

    rev_a, ga = load_submission(reviewer_a_csv, expected_keys)
    rev_b, gb = load_submission(reviewer_b_csv, expected_keys)
    if rev_a == rev_b:
        raise ValueError(f"Submissions are not independent: identical reviewer_id {rev_a!r}")

    ind_path = independence_record or (pkg_dir / "recruitment" / "reviewer_independence_record.json")
    ind_doc = validate_independence_record(ind_path, rev_a, rev_b, require_verified=(out_dataset is not None))

    all_keys = sorted(expected_keys)
    pairs = [(ga[k], gb[k]) for k in all_keys]
    units = [[ga[k], gb[k]] for k in all_keys]

    raw_agree = sum(1 for a, b in pairs if a == b) / len(pairs)
    k_quad = cohens_kappa(pairs, weighted=True)
    k_unw = cohens_kappa(pairs, weighted=False)
    alpha_ord = krippendorffs_alpha(units, ordinal=True)
    alpha_nom = krippendorffs_alpha(units, ordinal=False)

    out_dir.mkdir(parents=True, exist_ok=True)
    disagreements = []
    severity_counts = {"minor_1pt": 0, "major_2pt": 0}
    pattern_counts: dict[str, int] = {}

    for qid, sid in all_keys:
        a, b = ga[(qid, sid)], gb[(qid, sid)]
        if a != b:
            sev = "major_2pt" if abs(a - b) == 2 else "minor_1pt"
            severity_counts[sev] += 1
            pat = f"{min(a, b)}_vs_{max(a, b)}"
            pattern_counts[pat] = pattern_counts.get(pat, 0) + 1
            meta = by_blind[qid]
            disagreements.append(
                {
                    "blind_query_id": qid,
                    "original_query_id": meta["original_query_id"],
                    "split": meta["split"],
                    "skill_id": sid,
                    "grade_a": a,
                    "grade_b": b,
                    "severity": sev,
                    "adjudicator_id": "",
                    "adjudicated_grade": "",
                    "rationale": "",
                    "adjudicated_at_utc": "",
                }
            )

    dis_csv = out_dir / "disagreements.csv"
    with dis_csv.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(
            f,
            fieldnames=[
                "blind_query_id",
                "original_query_id",
                "split",
                "skill_id",
                "grade_a",
                "grade_b",
                "severity",
                "adjudicator_id",
                "adjudicated_grade",
                "rationale",
                "adjudicated_at_utc",
            ],
        )
        w.writeheader()
        w.writerows(disagreements)

    undefined_reasons = {}
    if k_quad is None:
        undefined_reasons["cohens_kappa_quadratic"] = "zero_expected_chance_disagreement"
    if k_unw is None:
        undefined_reasons["cohens_kappa_unweighted"] = "zero_expected_chance_disagreement"
    if alpha_ord is None:
        undefined_reasons["krippendorffs_alpha_ordinal"] = "zero_expected_disagreement"
    if alpha_nom is None:
        undefined_reasons["krippendorffs_alpha_nominal"] = "zero_expected_disagreement"

    summary = {
        "data_origin": "SYNTHETIC_TEST_FIXTURE" if synthetic_fixture else "INDEPENDENT_SUBMISSION",
        "package_version": manifest["package_version"],
        "source_dataset_sha256": ds_sha,
        "independence_status": ind_doc.get("status"),
        "independence_verified": bool(ind_doc.get("independence_verified") is True),
        "reviewer_a": rev_a,
        "reviewer_b": rev_b,
        "annotation_units": len(all_keys),
        "missing_units": 0,
        "missing_data_handling": "complete_cases_only (incomplete submissions rejected fail-closed)",
        "ordinal_scale": "0=irrelevant, 1=partially relevant, 2=strongly relevant",
        "observed_agreement": round(raw_agree, 4),
        "cohens_kappa_quadratic": None if k_quad is None else round(k_quad, 4),
        "cohens_kappa_quadratic_ci95": bootstrap_ci(pairs, lambda ps: cohens_kappa(ps, weighted=True)),
        "bootstrap_note": "500-sample unit bootstrap over 532 (query, skill) pairs; ignores within-query clustering.",
        "cohens_kappa_unweighted": None if k_unw is None else round(k_unw, 4),
        "krippendorffs_alpha_ordinal": None if alpha_ord is None else round(alpha_ord, 4),
        "krippendorffs_alpha_nominal": None if alpha_nom is None else round(alpha_nom, 4),
        "undefined_reasons": undefined_reasons,
        "disagreement_count": len(disagreements),
        "severity_counts": severity_counts,
        "pattern_counts": pattern_counts,
    }

    if adjudicated_csv is not None:
        if not adjudicated_csv.is_file():
            raise FileNotFoundError(f"Adjudicated log not found: {adjudicated_csv}")
        adj_rows: dict[tuple[str, str], dict] = {}
        with adjudicated_csv.open("r", encoding="utf-8-sig", newline="") as f:
            for row in csv.DictReader(f):
                qid = (row.get("blind_query_id") or "").strip()
                sid = (row.get("skill_id") or "").strip()
                key = (qid, sid)
                if key not in expected_keys:
                    raise ValueError(f"Unknown (blind_query_id, skill_id) in adjudication log: {key}")
                if key in adj_rows:
                    raise ValueError(f"Duplicate adjudication row for {key}")
                raw = (row.get("adjudicated_grade") or "").strip()
                adj_id = (row.get("adjudicator_id") or "").strip()
                rat = (row.get("rationale") or "").strip()
                ts_norm = normalize_utc_timestamp(row.get("adjudicated_at_utc") or "")
                if raw == "" or not adj_id or not rat:
                    raise ValueError(
                        f"Incomplete adjudication record for {key}: "
                        "adjudicator_id, adjudicated_grade, rationale, and adjudicated_at_utc are all required"
                    )
                g = int(raw)
                if g not in VALID_GRADES:
                    raise ValueError(f"Invalid adjudicated_grade {g!r} for {key}")
                adj_rows[key] = {"grade": g, "adjudicator_id": adj_id, "rationale": rat, "adjudicated_at_utc": ts_norm}

        disagreement_keys = {(d["blind_query_id"], d["skill_id"]) for d in disagreements}
        missing_adj = disagreement_keys - set(adj_rows.keys())
        unexpected_adj = set(adj_rows.keys()) - disagreement_keys
        if missing_adj:
            raise ValueError(f"Missing explicit adjudication for {len(missing_adj)} disagreement(s): {sorted(missing_adj)[:5]}")
        if unexpected_adj:
            raise ValueError(
                f"Unexpected adjudication for {len(unexpected_adj)} non-disagreement/agreement pair(s): {sorted(unexpected_adj)[:5]}"
            )

        summary["adjudicated_count"] = len(adj_rows)
        summary["unresolved_disagreements"] = 0

        if out_dataset is not None:
            final_grades: dict[tuple[str, str], int] = {}
            split_dist: dict[str, dict[str, int]] = {"tune": {"0": 0, "1": 0, "2": 0}, "eval": {"0": 0, "1": 0, "2": 0}}
            for qid, sid in all_keys:
                if (qid, sid) in adj_rows:
                    g = adj_rows[(qid, sid)]["grade"]
                else:
                    assert ga[(qid, sid)] == gb[(qid, sid)]
                    g = ga[(qid, sid)]
                meta = by_blind[qid]
                final_grades[(meta["original_query_id"], sid)] = g
                split_dist[meta["split"]][str(g)] += 1
            summary["split_grade_distribution"] = split_dist

            export_ts = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            ds = json.loads(source_dataset.read_text(encoding="utf-8-sig"))
            ds["review_status"] = "human-audited-v3"
            ds["adjudication_provenance"] = {
                "source_dataset_sha256": ds_sha,
                "package_version": manifest["package_version"],
                "reviewer_ids": [rev_a, rev_b],
                "adjudicator_ids": sorted({v["adjudicator_id"] for v in adj_rows.values()}),
                "adjudicated_count": len(adj_rows),
                "exported_at_utc": export_ts,
            }
            for q in ds["queries"]:
                orig_qid = q["id"]
                rel = {sid: g for (qk, sid), g in final_grades.items() if qk == orig_qid and g > 0}
                q["relevant"] = dict(sorted(rel.items()))
            if len(ds["queries"]) != 96:
                raise ValueError(f"Export validation failed: expected 96 queries, got {len(ds['queries'])}")
            out_text = json.dumps(ds, indent=4, ensure_ascii=False) + "\n"
            out_dataset.write_text(out_text, encoding="utf-8")
            summary["adjudicated_dataset_sha256"] = hashlib.sha256(out_text.encode("utf-8")).hexdigest()

    (out_dir / "AGREEMENT_SUMMARY.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return summary


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reviewer-a", type=Path, required=True)
    ap.add_argument("--reviewer-b", type=Path, required=True)
    ap.add_argument("--pkg-dir", type=Path, default=Path("benchmarks/v0.5/annotation_package"))
    ap.add_argument("--source-dataset", type=Path, default=Path("benchmarks/v0.5/real_queries_v3.json"))
    ap.add_argument("--out-dir", type=Path, default=Path("benchmarks/v0.5/annotation_package/analysis_out"))
    ap.add_argument("--adjudicated", type=Path, default=None)
    ap.add_argument("--out-dataset", type=Path, default=None)
    ap.add_argument("--independence-record", type=Path, default=None)
    args = ap.parse_args()
    summary = analyze(
        args.reviewer_a,
        args.reviewer_b,
        args.pkg_dir,
        args.source_dataset,
        args.out_dir,
        args.adjudicated,
        args.out_dataset,
        args.independence_record,
    )
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
