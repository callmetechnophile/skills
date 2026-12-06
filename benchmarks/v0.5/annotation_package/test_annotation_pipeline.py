#!/usr/bin/env python3
"""32-case test suite for the V0.5-AC-08 blind annotation & fail-closed scoring pipeline."""

import csv
import hashlib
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


class AnnotationPipelineTests(unittest.TestCase):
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

    def _copy_pkg(self, td: Path) -> Path:
        p = td / "pkg"
        p.mkdir()
        shutil.copytree(PKG_DIR / "reviewer", p / "reviewer")
        shutil.copytree(PKG_DIR / "private", p / "private")
        shutil.copytree(PKG_DIR / "recruitment", p / "recruitment")
        for doc in ("ANNOTATOR_INSTRUCTIONS.md", "README.md", "MANIFEST.json"):
            shutil.copy2(PKG_DIR / doc, p / doc)
        return p

    def _write_csv(self, path: Path, reviewer_id: str, fn) -> str:
        fieldnames = ["blind_query_id", "query", "skill_id", "skill_name", "skill_description", "reviewer_id", "grade", "notes"]
        with path.open("w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=fieldnames)
            w.writeheader()
            for idx, r in enumerate(self.rows):
                w.writerow({**r, "reviewer_id": reviewer_id, "grade": fn(idx), "notes": ""})
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def _write_verified_ind(self, path: Path, rev_a: str, sha_a: str, rev_b: str, sha_b: str) -> None:
        doc = {
            "schema_version": "1.0",
            "package_version": "1.3.0",
            "status": "VERIFIED",
            "independence_verified": True,
            "minimum_required_reviewers": 2,
            "reviewers": [
                {
                    "reviewer_id": rev_a,
                    "conflict_of_interest_declared": True,
                    "independent_grading_confirmed": True,
                    "no_coordination_confirmed": True,
                    "coordinator_verified": True,
                    "submitted_at_utc": "2026-12-06T01:00:00Z",
                    "submission_sha256": sha_a,
                },
                {
                    "reviewer_id": rev_b,
                    "conflict_of_interest_declared": True,
                    "independent_grading_confirmed": True,
                    "no_coordination_confirmed": True,
                    "coordinator_verified": True,
                    "submitted_at_utc": "2026-12-06T01:05:00Z",
                    "submission_sha256": sha_b,
                },
            ],
        }
        path.write_text(json.dumps(doc, indent=2), encoding="utf-8")

    # 1. Valid package passes integrity validation
    def test_01_valid_package_passes(self) -> None:
        m = validate_package.validate_package(PKG_DIR)
        self.assertEqual(m["package_version"], "1.3.0")

    # 2. Modified manifest artifact fails
    def test_02_modified_manifest_artifact_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            (p / "ANNOTATOR_INSTRUCTIONS.md").write_text("# tampered\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 3. Modified blinded JSON fails
    def test_03_modified_blinded_json_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            (p / "reviewer" / "blinded_candidates.json").write_text("{}", encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 4. Modified reviewer CSV template fails
    def test_04_modified_reviewer_csv_template_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            tpl = p / "reviewer" / "reviewer_a_template.csv"
            tpl.write_text(tpl.read_text(encoding="utf-8") + "# extra\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 5. Incorrect source dataset hash fails
    def test_05_incorrect_source_dataset_hash_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            m = json.loads((p / "MANIFEST.json").read_text(encoding="utf-8"))
            m["source_dataset_sha256"] = "0" * 64
            (p / "MANIFEST.json").write_text(json.dumps(m), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 6. Incorrect evaluation evidence hash fails
    def test_06_incorrect_eval_evidence_hash_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            m = json.loads((p / "MANIFEST.json").read_text(encoding="utf-8"))
            m["evaluation_evidence_sha256"] = "0" * 64
            (p / "MANIFEST.json").write_text(json.dumps(m), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 7. Missing package file fails
    def test_07_missing_package_file_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            (p / "private" / "reconciliation_mapping.json").unlink()
            with self.assertRaises(FileNotFoundError):
                validate_package.validate_package(p)

    # 8. Unexpected private/reviewer file fails
    def test_08_unexpected_file_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            (p / "reviewer" / "leaked_notes.txt").write_text("oops\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 9, 10, 11. Split, domain, and original query ID leakage fail
    def test_09_to_11_leakage_checks_fail(self) -> None:
        for field, val in (("split", "eval"), ("domain", "rust"), ("blind_query_id", "t01")):
            with tempfile.TemporaryDirectory() as td:
                p = self._copy_pkg(Path(td))
                bpath = p / "reviewer" / "blinded_candidates.json"
                doc = json.loads(bpath.read_text(encoding="utf-8"))
                doc["queries"][0][field] = val
                bpath.write_text(json.dumps(doc), encoding="utf-8")
                m = json.loads((p / "MANIFEST.json").read_text(encoding="utf-8"))
                m["files_sha256"]["reviewer/blinded_candidates.json"] = hashlib.sha256(bpath.read_bytes()).hexdigest()
                (p / "MANIFEST.json").write_text(json.dumps(m), encoding="utf-8")
                with self.assertRaises(ValueError):
                    validate_package.validate_package(p)

    # 12 & 13. Candidate duplication and missing candidate fail
    def test_12_13_duplicate_and_missing_candidate_fail(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            bpath = p / "reviewer" / "blinded_candidates.json"
            doc = json.loads(bpath.read_text(encoding="utf-8"))
            doc["queries"][0]["candidates"].append(doc["queries"][0]["candidates"][0])
            bpath.write_text(json.dumps(doc), encoding="utf-8")
            m = json.loads((p / "MANIFEST.json").read_text(encoding="utf-8"))
            m["files_sha256"]["reviewer/blinded_candidates.json"] = hashlib.sha256(bpath.read_bytes()).hexdigest()
            (p / "MANIFEST.json").write_text(json.dumps(m), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

        with tempfile.TemporaryDirectory() as td:
            p = self._copy_pkg(Path(td))
            bpath = p / "reviewer" / "blinded_candidates.json"
            doc = json.loads(bpath.read_text(encoding="utf-8"))
            doc["queries"][0]["candidates"].pop()
            bpath.write_text(json.dumps(doc), encoding="utf-8")
            m = json.loads((p / "MANIFEST.json").read_text(encoding="utf-8"))
            m["files_sha256"]["reviewer/blinded_candidates.json"] = hashlib.sha256(bpath.read_bytes()).hexdigest()
            (p / "MANIFEST.json").write_text(json.dumps(m), encoding="utf-8")
            with self.assertRaises(ValueError):
                validate_package.validate_package(p)

    # 14, 15, 16, 17, 18. Submission validation failures
    def test_14_to_18_submission_validation_failures(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            # 14: missing grade
            self._write_csv(ra, "rev_a", lambda i: "" if i == 0 else str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out", synthetic_fixture=True)
            # 15: duplicate grade
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            lines = ra.read_text(encoding="utf-8").splitlines()
            ra.write_text("\n".join(lines + [lines[1]]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out", synthetic_fixture=True)
            # 16: invalid grade
            self._write_csv(ra, "rev_a", lambda i: "9" if i == 0 else str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out", synthetic_fixture=True)
            # 17: coverage mismatch
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            lines = ra.read_text(encoding="utf-8").splitlines()
            ra.write_text("\n".join(lines[:-1]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out", synthetic_fixture=True)
            # 18: same reviewer identity
            self._write_csv(ra, "same_id", lambda i: str(i % 3))
            self._write_csv(rb, "same_id", lambda i: str(i % 3))
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, t / "out", synthetic_fixture=True)

    # 19 & 20. Missing or unverified reviewer independence
    def test_19_20_independence_record_enforcement(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            self._write_csv(rb, "rev_b", lambda i: str(i % 3))
            with self.assertRaises(FileNotFoundError):
                score_annotations.analyze(
                    ra, rb, PKG_DIR, self.source_dataset, t / "out", independence_record=t / "missing.json", synthetic_fixture=True
                )
            out_ds = t / "blocked.json"
            with self.assertRaises(ValueError):
                score_annotations.analyze(
                    ra, rb, PKG_DIR, self.source_dataset, t / "out", out_dataset=out_ds, synthetic_fixture=True
                )
            self.assertFalse(out_ds.exists())
            # Mismatched submission_sha256 must fail closed on verified export
            bad_ind = t / "bad_sha_ind.json"
            self._write_verified_ind(bad_ind, "rev_a", "0" * 64, "rev_b", "1" * 64)
            with self.assertRaises(ValueError):
                score_annotations.validate_independence_record(
                    bad_ind,
                    "rev_a",
                    "rev_b",
                    require_verified=True,
                    expected_shas={"rev_a": "a" * 64, "rev_b": "b" * 64},
                )

    # 21-28 & 31. Adjudication coverage, timestamps, rationale, adjudicator, and 96-query export
    def test_21_to_28_and_31_adjudication_and_export(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            ra, rb = t / "ra.csv", t / "rb.csv"
            sha_a = self._write_csv(ra, "rev_a", lambda i: str(i % 3))
            sha_b = self._write_csv(rb, "rev_b", lambda i: str((i + 1) % 3) if i < 4 else str(i % 3))
            ind = t / "ind.json"
            self._write_verified_ind(ind, "rev_a", sha_a, "rev_b", sha_b)
            out_dir = t / "out"
            score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, independence_record=ind, synthetic_fixture=True)
            with (out_dir / "disagreements.csv").open("r", encoding="utf-8") as f:
                dis_rows = list(csv.DictReader(f))

            def write_adj(rows, fname) -> Path:
                p = t / fname
                with p.open("w", newline="", encoding="utf-8") as f:
                    w = csv.DictWriter(f, fieldnames=list(dis_rows[0].keys()))
                    w.writeheader()
                    w.writerows(rows)
                return p

            valid_rows = [
                {**r, "adjudicator_id": "adj_1", "adjudicated_grade": r["grade_b"], "rationale": "Rubric check", "adjudicated_at_utc": "2026-12-06T02:00:00Z"}
                for r in dis_rows
            ]
            # 21: missing adjudication
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(valid_rows[:-1], "m.csv"), independence_record=ind, synthetic_fixture=True)
            # 22 & 24: unexpected / non-disagreement adjudication
            extra_row = {**valid_rows[0], "blind_query_id": self.rows[10]["blind_query_id"], "skill_id": self.rows[10]["skill_id"]}
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(valid_rows + [extra_row], "u.csv"), independence_record=ind, synthetic_fixture=True)
            # 23: duplicate adjudication
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(valid_rows + [valid_rows[0]], "d.csv"), independence_record=ind, synthetic_fixture=True)
            # 25: missing rationale
            bad_rat = [dict(r) for r in valid_rows]
            bad_rat[0]["rationale"] = ""
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(bad_rat, "nr.csv"), independence_record=ind, synthetic_fixture=True)
            # 26: missing adjudicator_id
            bad_adj = [dict(r) for r in valid_rows]
            bad_adj[0]["adjudicator_id"] = ""
            with self.assertRaises(ValueError):
                score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(bad_adj, "na.csv"), independence_record=ind, synthetic_fixture=True)
            # 27: invalid UTC timestamp
            for bad_ts in ("", "2026-12-06 02:00:00", "2026-12-06T02:00:00+05:30", "not-a-date"):
                bad_t = [dict(r) for r in valid_rows]
                bad_t[0]["adjudicated_at_utc"] = bad_ts
                with self.assertRaises(ValueError):
                    score_annotations.analyze(ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(bad_t, "nt.csv"), independence_record=ind, synthetic_fixture=True)

            # 28 & 31: synthetic fixture blocked from human-audited-v3 export; real-record export succeeds
            blocked_ds = t / "blocked_synthetic.json"
            with self.assertRaises(ValueError):
                score_annotations.analyze(
                    ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(valid_rows, "ok_syn.csv"), out_dataset=blocked_ds, independence_record=ind, synthetic_fixture=True
                )
            self.assertFalse(blocked_ds.exists())

            out_ds = t / "human_audited.json"
            summary = score_annotations.analyze(
                ra, rb, PKG_DIR, self.source_dataset, out_dir, adjudicated_csv=write_adj(valid_rows, "ok.csv"), out_dataset=out_ds, independence_record=ind, synthetic_fixture=False
            )
            self.assertEqual(summary["adjudicated_count"], 4)
            self.assertEqual(summary["unresolved_disagreements"], 0)
            self.assertEqual(summary["data_origin"], "INDEPENDENT_SUBMISSION")
            exported = json.loads(out_ds.read_text(encoding="utf-8"))
            self.assertEqual(len(exported["queries"]), 96)
            self.assertEqual(exported["review_status"], "human-audited-v3")

    # 29 & 30 & 32. Statistical exact fixtures, null on undefined, and synthetic origin label
    def test_29_30_32_statistics_and_undefined_null(self) -> None:
        pairs = [(0, 0), (1, 1), (2, 2), (0, 2)]
        self.assertAlmostEqual(score_annotations.cohens_kappa(pairs, weighted=False), 7.0 / 11.0, places=5)
        self.assertAlmostEqual(score_annotations.cohens_kappa(pairs, weighted=True), 5.0 / 13.0, places=5)
        self.assertIsNone(score_annotations.cohens_kappa([(0, 0), (0, 0)], weighted=True))
        self.assertIsNone(score_annotations.krippendorffs_alpha([[0, 0], [0, 0]], ordinal=True))

        # Verify empty/malformed CLI exits non-zero
        with tempfile.TemporaryDirectory() as td:
            empty_csv = Path(td) / "empty.csv"
            empty_csv.write_text("", encoding="utf-8")
            res = subprocess.run(
                [sys.executable, str(PKG_DIR / "score_annotations.py"), "--reviewer-a", str(empty_csv), "--reviewer-b", str(PKG_DIR / "reviewer" / "reviewer_b_template.csv")],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res.returncode, 0)

    def test_33_single_reviewer_provisional_success_and_provenance(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            rs = t / "rs.csv"
            sha_s = self._write_csv(rs, "reviewer_single", lambda i: str(i % 3))
            out_dir = t / "out_single"
            out_ds = t / "provisional.json"
            summary = score_annotations.analyze_single(
                rs,
                PKG_DIR,
                self.source_dataset,
                out_dir,
                eval_json=ROOT / "docs" / "release" / "v0.5" / "evidence" / "m3-retrieval-eval.json",
                out_dataset=out_ds,
                synthetic_fixture=False,
                submitted_at_utc="2026-12-06T03:00:00Z",
            )
            self.assertEqual(summary["evaluation_mode"], "single-reviewer")
            self.assertEqual(summary["review_status"], "single-reviewer-provisional")
            self.assertEqual(summary["ac08_status"], "NOT VERIFIED")
            self.assertEqual(summary["data_origin"], "SINGLE_HUMAN_SUBMISSION")
            self.assertEqual(summary["reviewer_id"], "reviewer_single")
            self.assertEqual(summary["submission_sha256"], sha_s)
            self.assertEqual(summary["package_version"], "1.3.0")
            self.assertEqual(summary["annotation_units"], 532)
            self.assertFalse(summary["inter_rater_agreement_applicable"])
            self.assertFalse(summary["adjudication_required"])
            self.assertIsNone(summary["cohens_kappa_quadratic"])
            self.assertIsNone(summary["cohens_kappa_unweighted"])
            self.assertIsNone(summary["krippendorffs_alpha_ordinal"])
            self.assertIsNone(summary["krippendorffs_alpha_nominal"])
            self.assertEqual(summary["undefined_reasons"]["cohens_kappa_quadratic"], "not_applicable_single_reviewer")
            self.assertFalse((out_dir / "disagreements.csv").exists())
            self.assertTrue((out_dir / "SINGLE_REVIEWER_SUMMARY.json").is_file())
            self.assertIn("eval", summary["retrieval_metrics_top3_by_split"])
            self.assertIn("neural_only", summary["retrieval_metrics_top3_by_split"]["eval"])

            exported = json.loads(out_ds.read_text(encoding="utf-8"))
            self.assertEqual(len(exported["queries"]), 96)
            self.assertEqual(exported["review_status"], "single-reviewer-provisional")
            self.assertEqual(exported["ac08_status"], "NOT VERIFIED")
            self.assertEqual(exported["provisional_provenance"]["submission_sha256"], sha_s)

    def test_34_single_reviewer_validation_failures(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            rs = t / "rs.csv"
            out_dir = t / "out"
            eval_json = ROOT / "docs" / "release" / "v0.5" / "evidence" / "m3-retrieval-eval.json"

            # Incomplete coverage (dropped row)
            self._write_csv(rs, "reviewer_single", lambda i: str(i % 3))
            lines = rs.read_text(encoding="utf-8").splitlines()
            rs.write_text("\n".join(lines[:-1]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze_single(rs, PKG_DIR, self.source_dataset, out_dir, eval_json=eval_json, synthetic_fixture=True)

            # Duplicate candidate annotation
            self._write_csv(rs, "reviewer_single", lambda i: str(i % 3))
            lines = rs.read_text(encoding="utf-8").splitlines()
            rs.write_text("\n".join(lines + [lines[1]]) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                score_annotations.analyze_single(rs, PKG_DIR, self.source_dataset, out_dir, eval_json=eval_json, synthetic_fixture=True)

            # Invalid grades
            for bad_grade in ("", "9", "-1", "abc"):
                self._write_csv(rs, "reviewer_single", lambda i, bg=bad_grade: bg if i == 0 else str(i % 3))
                with self.assertRaises(ValueError):
                    score_annotations.analyze_single(rs, PKG_DIR, self.source_dataset, out_dir, eval_json=eval_json, synthetic_fixture=True)

    def test_35_single_reviewer_promotion_blocked_and_synthetic_cli(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            t = Path(td)
            rs = t / "rs.csv"
            self._write_csv(rs, "reviewer_single", lambda i: str(i % 3))
            out_dir = t / "out_cli"
            out_ds = t / "cannot_promote.json"
            eval_json = ROOT / "docs" / "release" / "v0.5" / "evidence" / "m3-retrieval-eval.json"

            # Promotion attempt fails closed in API
            with self.assertRaises(ValueError):
                score_annotations.analyze_single(
                    rs, PKG_DIR, self.source_dataset, out_dir, eval_json=eval_json, out_dataset=out_ds, promote_human_audited=True
                )
            self.assertFalse(out_ds.exists())

            # Promotion attempt fails closed in CLI
            res_promote = subprocess.run(
                [
                    sys.executable,
                    str(PKG_DIR / "score_annotations.py"),
                    "--mode",
                    "single",
                    "--reviewer-single",
                    str(rs),
                    "--out-dir",
                    str(out_dir),
                    "--out-dataset",
                    str(out_ds),
                    "--promote-human-audited",
                ],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(res_promote.returncode, 0)
            self.assertFalse(out_ds.exists())

            # CLI --synthetic-fixture tags SINGLE_REVIEWER_SUMMARY.json as SYNTHETIC_TEST_FIXTURE
            res_syn = subprocess.run(
                [
                    sys.executable,
                    str(PKG_DIR / "score_annotations.py"),
                    "--reviewer-single",
                    str(rs),
                    "--out-dir",
                    str(out_dir),
                    "--synthetic-fixture",
                ],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res_syn.returncode, 0, msg=res_syn.stderr)
            summary = json.loads((out_dir / "SINGLE_REVIEWER_SUMMARY.json").read_text(encoding="utf-8"))
            self.assertEqual(summary["data_origin"], "SYNTHETIC_TEST_FIXTURE")
            self.assertEqual(summary["review_status"], "single-reviewer-provisional")


if __name__ == "__main__":
    unittest.main()
