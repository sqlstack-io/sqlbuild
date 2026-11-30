"""Release PR freshness check command entrypoint."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from scripts.release_pr_current._helpers.history import release_commits, unlisted_commits
from scripts.release_pr_current.models import UnlistedCommit


def run_release_pr_current_check(argv: list[str] | None = None) -> int:
    """Fail a merge group whose release commit's changelog omits commits that land with it."""
    parser: argparse.ArgumentParser = argparse.ArgumentParser(
        description=run_release_pr_current_check.__doc__
    )
    _ = parser.add_argument("--base", required=True, help="The merge group's base commit.")
    _ = parser.add_argument("--head", required=True, help="The merge group's head commit.")
    _ = parser.add_argument("--repo", type=Path, default=Path.cwd(), help="The repository root.")
    arguments: argparse.Namespace = parser.parse_args(argv)
    releases: list[str] = release_commits(
        repo=arguments.repo, base=arguments.base, head=arguments.head
    )
    if not releases:
        print("No release commit in this merge group.")
        return 0
    stale: bool = False
    for release in releases:
        unlisted: list[UnlistedCommit] = unlisted_commits(repo=arguments.repo, release=release)
        if unlisted:
            stale = True
            print(
                f"Release commit {release[:7]} does not list {len(unlisted)} releasable "
                "commit(s) that land with it:",
                file=sys.stderr,
            )
            for commit in unlisted:
                print(f"  {commit.sha[:7]} {commit.subject}", file=sys.stderr)
    if stale:
        print(
            "Main has changes newer than this release pull request. Wait for Release Please to "
            "refresh it; the delivery workflow queues it again.",
            file=sys.stderr,
        )
        return 1
    print("The release pull request lists every releasable commit that lands with it.")
    return 0
