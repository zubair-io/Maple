"""Contract of the relative A/B perf gate (#6468)."""

import shlex
import sys
import unittest
from pathlib import Path

from perf_ab import Comparison, compare, main, medians, parse_metrics


def emit(metrics: str) -> str:
    return shlex.join([sys.executable, "-c", f"print({metrics!r})"])


class PerfAbTests(unittest.TestCase):
    def test_parses_the_last_line_as_metrics(self):
        self.assertEqual(parse_metrics('log line\n{"a": 1, "b": 2.5}\n'), {"a": 1.0, "b": 2.5})

    def test_rejects_non_objects(self):
        for text in ("[]", "{}", "3"):
            with self.subTest(text=text), self.assertRaises(ValueError):
                parse_metrics(text)

    def test_medians_ignore_outliers(self):
        runs = [{"a": 10.0}, {"a": 11.0}, {"a": 500.0}]
        self.assertEqual(medians(runs), {"a": 11.0})

    def test_compares_only_shared_metrics(self):
        result = compare({"a": 1.0, "old": 2.0}, {"a": 2.0, "new": 3.0})
        self.assertEqual([c.metric for c in result], ["a"])

    def test_small_absolute_changes_are_noise(self):
        self.assertFalse(Comparison("tiny", 0.2, 0.4).regressed(0.10))
        self.assertTrue(Comparison("real", 20.0, 25.0).regressed(0.10))
        self.assertFalse(Comparison("within", 20.0, 21.0).regressed(0.10))

    def test_fail_flag_turns_a_regression_into_exit_1(self):
        base, head = emit('{"a": 10}'), emit('{"a": 20}')
        self.assertEqual(main(["--base", base, "--head", head, "--runs", "1"]), 0)
        self.assertEqual(main(["--base", base, "--head", head, "--runs", "1", "--fail"]), 1)

    def test_missing_base_benchmark_skips(self):
        missing = str(Path("/nonexistent/browse-bench"))
        self.assertEqual(main(["--base", missing, "--head", emit('{"a": 1}'), "--fail"]), 0)

    def test_broken_head_benchmark_is_an_error(self):
        self.assertEqual(main(["--base", emit('{"a": 1}'), "--head", emit("oops"), "--runs", "1"]), 2)


if __name__ == "__main__":
    unittest.main()
