import copy
import io
import unittest
from contextlib import redirect_stdout

from lab import compare, expected_sweep, regression, summary


class LabTests(unittest.TestCase):
    def setUp(self):
        self.baseline = {
            "version": 1,
            "fixture": "fixture",
            "harness": "lab",
            "contracts": "lock",
            "host": {"cpu": "test"},
            "cases": {
                "host/test": {
                    "rows": 10000,
                    "ram": 262144,
                    "recall": 0.9,
                    "queries": 32,
                    "rounds": 3,
                    "samples_ns": [100] * 96,
                }
            },
        }
        self.after = copy.deepcopy(self.baseline)

    def check_run(self):
        with redirect_stdout(io.StringIO()):
            return compare(self.baseline, self.after, 0.05)

    def test_exact_sign_test(self):
        effect, p, bad = regression([100] * 32, [110] * 32, 0.05, 0.01)
        self.assertAlmostEqual(effect, 0.1)
        self.assertEqual(p, 2**-32)
        self.assertTrue(bad)
        self.assertFalse(regression([100] * 32, [105] * 32, 0.05, 0.01)[2])

    def test_repeated_queries_are_paired(self):
        data = self.after["cases"]["host/test"]
        data["samples_ns"] = [200] * 32 + [100] * 64
        self.assertEqual(self.check_run(), 0)
        data["samples_ns"] = [200] * 64 + [100] * 32
        self.assertEqual(self.check_run(), 1)

    def test_changed_work_or_quality_rejected(self):
        for field in ("recall", "ram", "rounds", "rows", "queries"):
            self.after = copy.deepcopy(self.baseline)
            self.after["cases"]["host/test"][field] = 0
            with self.assertRaises(ValueError):
                self.check_run()
        self.after["cases"].clear()
        with self.assertRaises(ValueError):
            self.check_run()

    def test_incomplete_samples_and_wrong_fixture_rejected(self):
        self.after["cases"]["host/test"]["samples_ns"].pop()
        with self.assertRaisesRegex(ValueError, "paired"):
            self.check_run()
        self.after["fixture"] = "different"
        with self.assertRaisesRegex(ValueError, "fixture"):
            self.check_run()

    def test_bundle_replay_requires_both_input_hashes(self):
        self.baseline["fixture"] = {"queries": "control", "bundle": "wiki"}
        for key in ("queries", "bundle"):
            self.after = copy.deepcopy(self.baseline)
            self.after["fixture"][key] = "different"
            with self.assertRaisesRegex(ValueError, "fixture"):
                self.check_run()

    def test_sweep_and_nearest_rank(self):
        self.assertEqual(len(expected_sweep()), 126)
        result = summary(list(range(1, 33)))
        self.assertEqual(
            [result[k] for k in ("p50_ns", "p95_ns", "p99_ns")], [16, 31, 32]
        )
        with self.assertRaises(ValueError):
            summary([0])
