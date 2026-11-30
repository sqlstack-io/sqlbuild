"""Direct wrapper for the release pull request freshness check."""

from __future__ import annotations

from scripts.release_pr_current.main.check import run_release_pr_current_check


def main(argv: list[str] | None = None) -> int:
    """Check that a merge group's release commit lists every releasable commit landing with it."""
    return run_release_pr_current_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
