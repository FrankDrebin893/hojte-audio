#!/usr/bin/env python3
"""Tests of tracks/site/score.py on made-up Lighthouse reports: python3 -I tracks/site/test-score.py"""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import score  # noqa: E402


def report(perf=0.9, a11y=1.0, lcp=1000.0, nbytes=5000.0, audits=None, runtime_error=None):
    audits = audits if audits is not None else {"a": (1, "binary"), "b": (None, "notApplicable")}
    r = {
        "categories": {
            "performance": {"score": perf},
            "accessibility": {"score": a11y, "auditRefs": [{"id": k} for k in audits]},
            "best-practices": {"score": 1.0},
            "seo": {"score": 1.0},
        },
        "audits": {
            "largest-contentful-paint": {"numericValue": lcp},
            "total-byte-weight": {"numericValue": nbytes},
            **{k: {"score": s, "scoreDisplayMode": m} for k, (s, m) in audits.items()},
        },
    }
    if runtime_error:
        r["runtimeError"] = runtime_error
    return r


def write(d, name, r):
    p = os.path.join(d, name)
    json.dump(r, open(p, "w"))
    return p


class Measures(unittest.TestCase):
    def setUp(self):
        self._d = tempfile.TemporaryDirectory()
        self.d = self._d.name

    def tearDown(self):
        self._d.cleanup()

    def test_a_report_is_read_into_scores_out_of_100(self):
        m = score.measure(write(self.d, "a.json", report()))
        self.assertAlmostEqual(m["performance"], 90.0)
        self.assertEqual(m["accessibility"], 100.0)
        self.assertEqual(m["lcp_ms_lower"], 1000.0)
        self.assertEqual(m["total_bytes_lower"], 5000.0)
        self.assertEqual(m["a11y_failures_lower"], 0.0)

    def test_a_failed_audit_counts_even_with_no_weight_and_a_not_applicable_one_does_not(self):
        audits = {"a": (0, "binary"), "b": (0.5, "numeric"), "c": (None, "notApplicable"), "d": (None, "manual"), "e": (1, "binary")}
        self.assertEqual(score.measure(write(self.d, "a.json", report(a11y=1.0, audits=audits)))["a11y_failures_lower"], 2.0)

    def test_a_nan_or_a_missing_number_stops_the_run(self):
        for bad in (report(perf=None), report(lcp=float("nan")), report(nbytes=None), report(audits={"a": (None, "binary")})):
            with self.assertRaises(SystemExit):
                score.measure(write(self.d, "bad.json", bad))

    def test_a_report_with_a_runtime_error_or_that_is_not_there_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.measure(write(self.d, "err.json", report(runtime_error={"code": "NO_FCP"})))
        with self.assertRaises(SystemExit):
            score.measure(os.path.join(self.d, "missing.json"))
        open(os.path.join(self.d, "junk.json"), "w").write("not json")
        with self.assertRaises(SystemExit):
            score.measure(os.path.join(self.d, "junk.json"))

    def test_the_card_averages_the_scores_and_sums_the_failures(self):
        a = write(self.d, "p-390-1.json", report(perf=0.8, lcp=1000.0, audits={"x": (0, "binary")}))
        b = write(self.d, "q-1440-1.json", report(perf=1.0, lcp=2000.0, audits={"x": (0, "binary")}))

        class Args:
            links = "1"
            reports = [a, b]
            set = "train"

        import contextlib
        import io

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            score.card(Args)
        card = json.loads(out.getvalue())
        self.assertEqual(card["target"]["performance"], 90.0)
        self.assertEqual(card["target"]["lcp_ms_lower"], 1500.0)
        self.assertEqual(card["target"]["a11y_failures_lower"], 2.0)
        self.assertEqual(card["guards"], {"links_ok": 1.0})

    def test_the_median_of_the_runs_of_a_page_is_kept_and_uneven_runs_stop_the_run(self):
        runs = [write(self.d, f"p-390-{i}.json", report(lcp=lcp)) for i, lcp in enumerate((900.0, 29000.0, 950.0), 1)]
        self.assertEqual(score.medians(runs)["p-390"]["lcp_ms_lower"], 950.0)
        other = write(self.d, "q-390-1.json", report())
        with self.assertRaises(SystemExit):
            score.medians(runs + [other])
        with self.assertRaises(SystemExit):
            score.medians([write(self.d, "weird.json", report())])


if __name__ == "__main__":
    unittest.main()
