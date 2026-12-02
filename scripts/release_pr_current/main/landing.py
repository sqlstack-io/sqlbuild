"""Command entrypoint listing the commits that would change the open release pull request."""

from __future__ import annotations

import argparse
from pathlib import Path

from scripts.release_pr_current._helpers.history import landing_commits


def run_landing_commits(argv: list[str] | None = None) -> int:
    """Print each releasable commit in BASE..HEAD, which would change the open release PR."""
    parser: argparse.ArgumentParser = argparse.ArgumentParser(
        description=run_landing_commits.__doc__
    )
    _ = parser.add_argument("--base", required=True, help="The commit the release was built on.")
    _ = parser.add_argument("--head", required=True, help="The commit that would land.")
    _ = parser.add_argument("--repo", type=Path, default=Path.cwd(), help="The repository root.")
    arguments: argparse.Namespace = parser.parse_args(argv)
    for commit in landing_commits(repo=arguments.repo, base=arguments.base, head=arguments.head):
        print(f"{commit.sha[:10]} {commit.subject}")
    return 0
