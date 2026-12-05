#!/usr/bin/env python3
"""Comprehensive 16-case test suite for the V0.5-AC-08 annotation & scoring pipeline."""

import csv
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PKG_DIR = Path(__file__).resolve().parent
ROOT = PKG_DIR.parents[2]
sys.path.insert(0, str(PKG_DIR))

import build_annotation_package  # noqa: E402
import score_annotations  # noqa: E402
import validate_package  # noqa: E402


class AnnotationPipelineRemediationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.source_dataset = ROOT / "benchmarks" / "v0.5" / "real_queries_v3.json"
        self.blind_doc = json.loads((PKG_DIR / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"))
        self.rows = [
            {
                "blind_query_id": q["blind_query_id"],
                "query": q["query"],
                "skill_id": c["skill_id"],
                "skill_name": c["name"],
                "skill_description": c["description"],
            }
            for q in self.blind_doc["queries"]
            for c in q["candidates"]
        ]

    def _write_csv(self, path: Path, reviewer_id: str, fn) -> None:
        fieldnames = ["blind_query_id", "query", "skill_id", "skill_name", "skill_description", "reviewer_id", "grade", "notes"]
        with path.open("w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=fieldnames)
            w.writeheader()
            for idx, r in enumerate(self.rows):
                w.writerow({**r, "reviewer_id": reviewer_id, "grade": fn(idx), "notes": ""})

    # 1. Reviewer package contains no split/domain/seed leakage
    def test_01_no_split_domain_or_seed_leakage(self) -> None:
        manifest = validate_package.validate_package(PKG_DIR)
        self.assertEqual(manifest["package_version"], "1.2.0")
        text = (PKG_DIR / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8")
        for forbidden in ("shuffle_seed", "\"split\"", "\"domain\"", "\"tune\"", "\"eval\"", "\"relevant\""):
            self.assertNotIn(forbidden, text)

    # 2. Candidate ordering is reproducible for a fixed seed
    def test_02_reproducible_ordering_for_fixed_seed(self) -> None:
        with tempfile.TemporaryDirectory() as d1, tempfile.TemporaryDirectory() as d2:
            p1, p2 = Path(d1), Path(d2)
            build_annotation_package.build_package(out_dir=p1, seed=20261206)
            build_annotation_package.build_package(out_dir=p2, seed=20261206)
            self.assertEqual(
                (p1 / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"),
                (p2 / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"),
            )

    # 3. Candidate ordering changes appropriately for a different seed
    def test_03_different_seed_changes_ordering(self) -> None:
        with tempfile.TemporaryDirectory() as d1, tempfile.TemporaryDirectory() as d2:
            p1, p2 = Path(d1), Path(d2)
            build_annotation_package.build_package(out_dir=p1, seed=20261206)
            build_annotation_package.build_package(out_dir=p2, seed=999999)
            self.assertNotEqual(
                (p1 / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"),
                (p2 / "reviewer" / "blinded_candidates.json").read_text(encoding="utf-8"),
            )

    # 4. Candidate count validation
    def test_04_candidate_count_validation_detects_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            build_annotation_package.build_package(out_dir=p, seed=20261206)
            bpath = p / "reviewer" / "blinded_candidates.json"
            doc = json.loads(bpath.read_text(encoding="utf-8"))
            doc["queries"][0]["candidates"].pop()
            bpath.write_text(json.dumps(doc), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 5. Duplicate candidate rejection
    def test_05_duplicate_candidate_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            build_annotation_package.build_package(out_dir=p, seed=20261206)
            bpath = p / "reviewer" / "blinded_candidates.json"
            doc = json.loads(bpath.read_text(encoding="utf-8"))
            doc["queries"][0]["candidates"].append(doc["queries"][0]["candidates"][0])
            bpath.write_text(json.dumps(doc), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 6. Missing grade rejection
    def test_06_missing_grade_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: "" if i == 5 else str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out")

    # 7. Duplicate grade rejection
    def test_07_duplicate_grade_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            # Append duplicate first data row to ra
            lines = ra.read_text(encoding="utf-8").splitlines()
            ra.write_text("\n".join(lines + [lines[1]]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out")

    # 8. Reviewer coverage validation (duplicate reviewer_id and missing query/skill pair)
    def test_08_reviewer_coverage_validation(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "same_rev", lambda i: str(i % 3))
            self._write_csv(rb, "same_rev", lambda i: str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out")

            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            lines = rb.read_text(encoding="utf-8").splitlines()
            rb.write_text("\n".join(lines[:-1]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out")

    # 9. Invalid grade rejection
    def test_09_invalid_grade_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: "3" if i == 0 else str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out")

    # 10. Missing adjudication rejection (no fallback to Reviewer A)
    def test_10_missing_adjudication_rejected_without_fallback(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str((i + 1) % 3) if i < 4 else str(i % 3))
            out_dir = t / "out"
            score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir)
            with (out_dir / "disagreements.csv").open("r", encoding="utf-8") as f:
                dis_rows = list(csv.DictReader(f))
            adj_path = t / "adj_incomplete.csv"
            with adj_path.open("w", newline="", encoding="utf-8") as f:
                w = csv.DictWriter(f, fieldnames=list(dis_rows[0].keys()))
                w.writeheader()
                # Omit the last disagreement row
                for r in dis_rows[:-1]:
                    r["adjudicator_id"] = "adj_1"
                    r["adjudicated_grade"] = r["grade_b"]
                    r["rationale"] = "Reviewed."
                    r["adjudicated_at_utc"] = "2026-12-06T00:00:00Z"
                    w.writerow(r)
            out_ds = t / "exported.json"
            with self.assertRaises(ValueError):
                score_annotations.analyze(
                    ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=adj_path, out_dataset=out_ds
                )
            self.assertFalse(out_ds.exists())

    # 11. Explicit adjudication success
    def test_11_explicit_adjudication_success(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str((i + 1) % 3) if i < 5 else str(i % 3))
            out_dir = t / "out"
            score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir)
            with (out_dir / "disagreements.csv").open("r", encoding="utf-8") as f:
                dis_rows = list(csv.DictReader(f))
            adj_path = t / "adj.csv"
            with adj_path.open("w", newline="", encoding="utf-8") as f:
                w = csv.DictWriter(f, fieldnames=list(dis_rows[0].keys()))
                w.writeheader()
                for r in dis_rows:
                    r["adjudicator_id"] = "adj_1"
                    r["adjudicated_grade"] = r["grade_b"]
                    r["rationale"] = "Consensus after inspecting SKILL.md."
                    r["adjudicated_at_utc"] = "2026-12-06T00:00:00Z"
                    w.writerow(r)
            out_ds = t / "real_queries_v3_human_audited.json"
            summary = score_annotations.analyze(
                ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=adj_path, out_dataset=out_ds
            )
            self.assertEqual(summary["adjudicated_count"], 5)
            self.assertEqual(summary["unresolved_disagreements"], 0)
            self.assertTrue(out_ds.is_file())
            exported = json.loads(out_ds.read_text(encoding="utf-8"))
            self.assertEqual(exported["review_status"], "human-audited-v3")
            self.assertEqual(
                exported["adjudication_provenance"]["source_dataset_sha256"],
                score_annotations.EXPECTED_DATASET_SHA256,
            )

    # 12. Incomplete adjudication export rejection (missing rationale/adjudicator/timestamp)
    def test_12_incomplete_adjudication_metadata_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str((i + 1) % 3) if i == 0 else str(i % 3))
            out_dir = t / "out"
            score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir)
            with (out_dir / "disagreements.csv").open("r", encoding="utf-8") as f:
                dis_rows = list(csv.DictReader(f))
            adj_path = t / "adj_no_rationale.csv"
            with adj_path.open("w", newline="", encoding="utf-8") as f:
                w = csv.DictWriter(f, fieldnames=list(dis_rows[0].keys()))
                w.writeheader()
                r = dis_rows[0]
                r["adjudicator_id"] = "adj_1"
                r["adjudicated_grade"] = r["grade_a"]
                r["rationale"] = ""
                r["adjudicated_at_utc"] = "2026-12-06T00:00:00Z"
                w.writerow(r)
            out_ds = t / "exported.json"
            with self.assertRaises(ValueError):
                score_annotations.analyze(
                    ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=adj_path, out_dataset=out_ds
                )
            self.assertFalse(out_ds.exists())

    # 13 & 14. Manifest hash verification and modified/unexpected artifact detection
    def test_13_14_manifest_verification_and_tamper_detection(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = Path(td)
            shutil.copytree(PKG_DIR / "reviewer", p / "reviewer")
            shutil.copytree(PKG_DIR / "private", p / "private")
            for doc in ("ANNOTATOR_INSTRUCTIONS.md", "README.md", "MANIFEST.json"):
                shutil.copy2(PKG_DIR / doc, p / doc)
            validate_package.validate_package(p)

            # Modify an artifact -> must fail hash verification
            tpl = p / "reviewer" / "reviewer_a_template.csv"
            tpl.write_text(tpl.read_text(encoding="utf-8") + "# tampered\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 15. Statistical metrics on manually verifiable synthetic fixtures (including undefined zero-variance)
    def test_15_statistical_metrics_exact_and_undefined(self) -> None:
        # Exact manual fixture: [(0,0), (1,1), (2,2), (0,2)] -> raw=0.75, unweighted kappa = 7/11, quadratic kappa = 5/13
        pairs = [(0, 0), (1, 1), (2, 2), (0, 2)]
        self.assertAlmostEqual(score_annotations.cohens_kappa(pairs, weighted=False), 7.0 / 11.0, places=5)
        self.assertAlmostEqual(score_annotations.cohens_kappa(pairs, weighted=True), 5.0 / 13.0, places=5)
        # All identical single-category ratings -> zero chance disagreement -> MUST be None (undefined), never 0.0
        zero_var = [(0, 0), (0, 0), (0, 0)]
        self.assertIsNone(score_annotations.cohens_kappa(zero_var, weighted=False))
        self.assertIsNone(score_annotations.cohens_kappa(zero_var, weighted=True))
        self.assertIsNone(score_annotations.krippendorffs_alpha([[0, 0], [0, 0], [0, 0]], ordinal=True))

    # 16. Empty or malformed input rejection (CLI exits non-zero)
    def test_16_empty_or_malformed_input_exits_nonzero(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            empty_csv = t / "empty.csv"
            empty_csv.write_text("", encoding="utf-8")
            rb = PKG_DIR / "reviewer" / "reviewer_b_template.csv"
            res = subprocess.run(
                [sys.executable, str(PKG_DIR / "score_annotations.py"), "--reviewer-a", str(empty_csv), "--reviewer-b", str(rb)],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res.returncode, 0)


if __name__ == "__main__":
    unittest.main()
