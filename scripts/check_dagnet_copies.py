"""Direct wrapper for the check that SQLBuild keeps no copies of DagNet's functions."""

from __future__ import annotations

from scripts.dagnet_copies.main.check import run_dagnet_copies_check


def main(argv: list[str] | None = None) -> int:
    """Fail when a SQLBuild function nearly matches a pinned DagNet function and isn't allowed."""
    return run_dagnet_copies_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
