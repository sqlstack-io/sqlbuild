"""Compare Heavy cache scenarios with the cold compile that populated their cache."""

import argparse

from scripts.compile_performance_ratio._helpers.heavy import heavy_samples, report_heavy
from scripts.compile_performance_ratio.constants import DEFAULT_RUNS


def compare_heavy(argv: list[str] | None = None) -> int:
    parser: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=DEFAULT_RUNS)
    parser.add_argument("--parts", nargs="+")
    args: argparse.Namespace = parser.parse_args(argv)
    if args.runs < 1:
        parser.error("--runs must be positive")
    return report_heavy(
        samples=heavy_samples(rounds=args.runs, parts=args.parts), enforce=not args.parts
    )
