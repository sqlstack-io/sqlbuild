"""Direct wrapper listing the commits that would change the open release pull request."""

from __future__ import annotations

from scripts.release_pr_current.main.landing import run_landing_commits


def main(argv: list[str] | None = None) -> int:
    """Print each releasable commit in BASE..HEAD, which would change the open release PR."""
    return run_landing_commits(argv)


if __name__ == "__main__":
    raise SystemExit(main())
