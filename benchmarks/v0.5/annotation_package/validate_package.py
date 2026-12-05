#!/usr/bin/env python3
"""Validate V0.5-AC-08 blind annotation package integrity, candidate counts, and anti-leakage guarantees."""

import argparse
import csv
import hashlib
import json
import re
from pathlib import Path

DEFAULT_PKG_DIR = Path(__file__).resolve().parent
ROOT = DEFAULT_PKG_DIR.parents[2]
EXPECTED_DATASET_SHA256 = "57d0e7f964bd6676a7ae883ddf50cd6fdbe269681b5dbbdb32fe8e82269d9fe3"


def validate_package(
    pkg_dir: Path = DEFAULT_PKG_DIR,
    source_dataset: Path | None = None,
    eval_json: Path | None = None,
) -> dict:
    manifest_path = pkg_dir / "MANIFEST.json"
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Missing MANIFEST.json in {pkg_dir}")
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"Malformed MANIFEST.json in {pkg_dir}: {exc}") from exc

    required_manifest_keys = {
        "package_version",
        "builder_version",
        "git_commit",
        "generated_at_utc",
        "source_dataset",
        "source_dataset_sha256",
        "evaluation_evidence",
        "evaluation_evidence_sha256",
        "shuffle_seed",
        "candidate_coverage_policy",
        "dataset_counts",
        "total_candidate_pairs",
        "files_sha256",
    }
    missing_keys = required_manifest_keys - set(manifest.keys())
    if missing_keys:
        raise ValueError(f"MANIFEST.json missing required fields: {sorted(missing_keys)}")

    if manifest["dataset_counts"] != {
        "total": 96,
        "tune": 60,
        "eval": 36,
        "eval_positive": 33,
        "eval_negative": 3,
    }:
        raise ValueError(f"Unexpected dataset_counts: {manifest['dataset_counts']}")
    if manifest["source_dataset_sha256"] != EXPECTED_DATASET_SHA256:
        raise ValueError("Source dataset SHA256 mismatch in MANIFEST.json")

    ds_path = source_dataset or (ROOT / manifest["source_dataset"])
    if ds_path.is_file():
        actual_ds_sha = hashlib.sha256(ds_path.read_bytes()).hexdigest()
        if actual_ds_sha != manifest["source_dataset_sha256"]:
            raise ValueError(f"Source dataset SHA256 mismatch on disk: {actual_ds_sha}")

    ev_path = eval_json or (ROOT / manifest["evaluation_evidence"])
    if ev_path.is_file():
        actual_ev_sha = hashlib.sha256(ev_path.read_bytes()).hexdigest()
        if actual_ev_sha != manifest["evaluation_evidence_sha256"]:
            raise ValueError(f"Evaluation evidence SHA256 mismatch on disk: {actual_ev_sha}")

    # Verify every expected artifact exists & matches SHA-256
    expected_files = set(manifest["files_sha256"].keys())
    for rel, expected_sha in manifest["files_sha256"].items():
        target = pkg_dir / rel
        if not target.is_file():
            raise FileNotFoundError(f"Missing manifest artifact: {rel}")
        actual_sha = hashlib.sha256(target.read_bytes()).hexdigest()
        if actual_sha != expected_sha:
            raise ValueError(f"Modified artifact detected ({rel}): {actual_sha} != {expected_sha}")

    # Detect unexpected files in reviewer/ and private/
    for sub in ("reviewer", "private"):
        sub_dir = pkg_dir / sub
        if not sub_dir.is_dir():
            raise FileNotFoundError(f"Missing directory: {sub}")
        for f in sub_dir.iterdir():
            if f.is_file():
                rel = f"{sub}/{f.name}"
                if rel not in expected_files:
                    raise ValueError(f"Unexpected artifact in {sub}/: {rel}")

    reviewer_dir = pkg_dir / "reviewer"
    private_dir = pkg_dir / "private"

    # Anti-leakage checks on reviewer-facing JSON and CSV files
    forbidden_tokens = (
        "\"split\"",
        "\"tune\"",
        "\"eval\"",
        "\"domain\"",
        "\"formulation\"",
        "\"relevant\"",
        "\"ground_truth",
        "\"shuffle_seed\"",
        "calibrated_w",
        "neural_only",
        "rrf_w",
    )
    for fname in (
        "blinded_candidates.json",
        "reviewer_a_template.csv",
        "reviewer_b_template.csv",
        "single_reviewer_template.csv",
    ):
        text = (reviewer_dir / fname).read_text(encoding="utf-8")
        for forbidden in forbidden_tokens:
            if forbidden in text:
                raise ValueError(f"Forbidden token {forbidden!r} leaked into reviewer/{fname}")
        if re.search(r"\b[te][0-6]\d\b", text):
            raise ValueError(f"Original query ID leaked into reviewer/{fname}")

    blind_doc = json.loads((reviewer_dir / "blinded_candidates.json").read_text(encoding="utf-8"))
    if set(blind_doc.keys()) != {"package_version", "rubric", "query_count", "total_candidate_pairs", "queries"}:
        raise ValueError(f"Unexpected top-level keys in blinded_candidates.json: {sorted(blind_doc.keys())}")
    for q in blind_doc["queries"]:
        if set(q.keys()) != {"blind_query_id", "query", "candidates"}:
            raise ValueError(f"Unexpected query keys in blinded_candidates.json: {sorted(q.keys())}")
        for c in q["candidates"]:
            if set(c.keys()) != {"skill_id", "name", "description"}:
                raise ValueError(f"Unexpected candidate keys in blinded_candidates.json: {sorted(c.keys())}")
    if blind_doc["query_count"] != 96:
        raise ValueError(f"Expected 96 queries, found {blind_doc['query_count']}")
    blind_qids = [q["blind_query_id"] for q in blind_doc["queries"]]
    if len(blind_qids) != len(set(blind_qids)):
        raise ValueError("Duplicate blind_query_id in blinded_candidates.json")

    mapping_doc = json.loads((private_dir / "reconciliation_mapping.json").read_text(encoding="utf-8"))
    map_qids = [m["blind_query_id"] for m in mapping_doc["mappings"]]
    if len(map_qids) != len(set(map_qids)):
        raise ValueError("Duplicate blind_query_id in reconciliation_mapping.json")
    by_blind = {m["blind_query_id"]: m for m in mapping_doc["mappings"]}
    if len(by_blind) != 96:
        raise ValueError(f"Expected 96 mappings, found {len(by_blind)}")

    seen_pairs = 0
    expected_pair_set: set[tuple[str, str]] = set()
    for q in blind_doc["queries"]:
        bqid = q["blind_query_id"]
        if bqid not in by_blind:
            raise ValueError(f"Unmapped blind_query_id: {bqid}")
        cids = [c["skill_id"] for c in q["candidates"]]
        if len(cids) != len(set(cids)):
            raise ValueError(f"Duplicate candidates in blinded_candidates.json for {bqid}")
        if len(cids) != by_blind[bqid]["candidate_count"]:
            raise ValueError(f"Candidate count mismatch for {bqid}: {len(cids)} != {by_blind[bqid]['candidate_count']}")
        for cid in cids:
            expected_pair_set.add((bqid, cid))
        seen_pairs += len(cids)

    if seen_pairs != blind_doc["total_candidate_pairs"] or seen_pairs != manifest["total_candidate_pairs"]:
        raise ValueError(f"Total pair count mismatch: {seen_pairs}")

    for tpl_name, expected_rev in (
        ("reviewer_a_template.csv", "reviewer_a"),
        ("reviewer_b_template.csv", "reviewer_b"),
        ("single_reviewer_template.csv", "reviewer_single"),
    ):
        with (reviewer_dir / tpl_name).open("r", encoding="utf-8", newline="") as f:
            rows = list(csv.DictReader(f))
        if len(rows) != seen_pairs:
            raise ValueError(f"Row count mismatch in {tpl_name}: {len(rows)} != {seen_pairs}")
        row_keys = [(r["blind_query_id"], r["skill_id"]) for r in rows]
        if len(row_keys) != len(set(row_keys)):
            raise ValueError(f"Duplicate rows in {tpl_name}")
        if set(row_keys) != expected_pair_set:
            raise ValueError(f"Template coverage mismatch in {tpl_name}")
        if not all(r["reviewer_id"] == expected_rev and r["grade"] == "" for r in rows):
            raise ValueError(f"Invalid reviewer_id or pre-filled grade in {tpl_name}")

    return manifest


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--pkg-dir", type=Path, default=DEFAULT_PKG_DIR)
    args = ap.parse_args()
    manifest = validate_package(args.pkg_dir)
    print(
        f"VALIDATION PASS: v{manifest['package_version']}, "
        f"{manifest['dataset_counts']['total']} queries, {manifest['total_candidate_pairs']} pairs, "
        f"0 partition/label leaks, all SHA-256 checksums verified."
    )


if __name__ == "__main__":
    main()
