"""Direct wrapper for same-runner compile performance comparison."""

from __future__ import annotations

import sys

from scripts.compile_performance_ratio.constants import HEAVY_KIND
from scripts.compile_performance_ratio.main.compare import compare_compile_performance
from scripts.compile_performance_ratio.main.heavy import compare_heavy


def main(argv: list[str] | None = None) -> int:
    """Compare base and head compiles on the same machine."""

    args: list[str] = sys.argv[1:] if argv is None else argv
    if args[:1] == [HEAVY_KIND]:
        return compare_heavy(args[1:])
    return compare_compile_performance(args)


if __name__ == "__main__":
    raise SystemExit(main())
