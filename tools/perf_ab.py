#!/usr/bin/env python3
"""Relative A/B perf gate: base build vs PR build on one runner (#6468).

    tools/perf_ab.py --base BASE_CMD --head HEAD_CMD [--runs 7]
                     [--threshold 0.10] [--fail]

Each command prints one JSON object of metric name to milliseconds. The two
commands run alternately (base, head, base, head, ...) so drift in the
runner's speed during the job lands on both sides. The gate compares each
metric's median and reports a regression when head's median is more than
`threshold` slower than base's and also slower by at least MIN_DELTA_MS, so
sub-millisecond metrics don't flag on noise.

`check-perf-ratchet.py` stays local-only because no CI machine is stable for
absolute times. A ratio measured on one machine in one job does not need one.

Exit codes: 0 no regression (or --fail not given), 1 regression with --fail,
2 a command failed or printed something that is not a metric object. A base
command that fails is reported and exits 0: the base branch may not have the
benchmark yet.
"""

from __future__ import annotations

import argparse
import json
import shlex
import statistics
import subprocess
import sys
from dataclasses import dataclass

MIN_DELTA_MS = 1.0


@dataclass(frozen=True)
class Comparison:
    metric: str
    base_ms: float
    head_ms: float

    @property
    def change(self) -> float:
        return (self.head_ms - self.base_ms) / self.base_ms if self.base_ms > 0 else 0.0

    def regressed(self, threshold: float) -> bool:
        return self.change > threshold and self.head_ms - self.base_ms >= MIN_DELTA_MS


def parse_metrics(text: str) -> dict[str, float]:
    parsed = json.loads(text.strip().splitlines()[-1])
    if not isinstance(parsed, dict) or not parsed:
        raise ValueError("expected a non-empty JSON object of metric -> ms")
    return {str(name): float(value) for name, value in parsed.items()}


def medians(runs: list[dict[str, float]]) -> dict[str, float]:
    names = set().union(*runs) if runs else set()
    return {
        name: statistics.median(run[name] for run in runs if name in run) for name in sorted(names)
    }


def compare(base: dict[str, float], head: dict[str, float]) -> list[Comparison]:
    return [Comparison(name, base[name], head[name]) for name in sorted(base.keys() & head.keys())]


def run_once(command: str) -> dict[str, float]:
    completed = subprocess.run(
        shlex.split(command), capture_output=True, text=True, check=True, timeout=600
    )
    return parse_metrics(completed.stdout)


def report(comparisons: list[Comparison], threshold: float) -> str:
    rows = [
        "| metric | base ms | head ms | change |",
        "| --- | ---: | ---: | ---: |",
        *(
            f"| {c.metric} | {c.base_ms:.2f} | {c.head_ms:.2f} | {c.change:+.1%}"
            f"{' **regressed**' if c.regressed(threshold) else ''} |"
            for c in comparisons
        ),
    ]
    return "\n".join(rows)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--threshold", type=float, default=0.10)
    parser.add_argument("--fail", action="store_true")
    args = parser.parse_args(argv)

    try:
        run_once(args.base)
    except (subprocess.SubprocessError, OSError, ValueError) as error:
        print(f"::notice::perf A/B skipped: the base build has no benchmark ({error})")
        return 0

    base_runs: list[dict[str, float]] = []
    head_runs: list[dict[str, float]] = []
    try:
        for _ in range(args.runs):
            base_runs.append(run_once(args.base))
            head_runs.append(run_once(args.head))
    except (subprocess.SubprocessError, OSError, ValueError) as error:
        print(f"::error::perf A/B benchmark failed: {error}")
        return 2

    comparisons = compare(medians(base_runs), medians(head_runs))
    print(report(comparisons, args.threshold))
    regressions = [c for c in comparisons if c.regressed(args.threshold)]
    for c in regressions:
        level = "error" if args.fail else "warning"
        print(f"::{level}::{c.metric} median {c.base_ms:.2f} -> {c.head_ms:.2f} ms ({c.change:+.1%})")
    return 1 if regressions and args.fail else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
