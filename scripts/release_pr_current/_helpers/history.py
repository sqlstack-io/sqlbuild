"""Release commits in a merge group, and the releasable commits each one's changelog leaves out."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import Any

from scripts.release_pr_current.constants import (
    BREAKING_FOOTERS,
    CHANGELOG_FILE,
    CONFIG_FILE,
    CONVENTIONAL_SUBJECT,
    MANIFEST_FILE,
)
from scripts.release_pr_current.models import UnlistedCommit

_FIELD_END: str = "\x00"
_RECORD_END: str = "\x1e"


def release_commits(*, repo: Path, base: str, head: str) -> list[str]:
    """The release commits in `base..head`, oldest first."""
    return git(
        repo=repo, arguments=("rev-list", "--reverse", f"{base}..{head}", "--", MANIFEST_FILE)
    ).split()


def unlisted_commits(*, repo: Path, release: str) -> list[UnlistedCommit]:
    """The releasable commits since the previous release that `release`'s changelog omits."""
    config: dict[str, Any] = json.loads((repo / CONFIG_FILE).read_text(encoding="utf-8"))
    visible: frozenset[str] = visible_types(config)
    excluded: tuple[str, ...] = excluded_paths(config)
    listed: str = git(repo=repo, arguments=("show", "--format=", release, "--", CHANGELOG_FILE))
    unlisted: list[UnlistedCommit] = []
    for sha, message in commits_since_previous_release(repo=repo, release=release):
        changed: str = git(
            repo=repo, arguments=("diff-tree", "--no-commit-id", "--name-only", "-r", sha)
        )
        if (
            releasable(message=message, visible=visible)
            and not only_excluded(changed_files=changed, excluded=excluded)
            and sha not in listed
        ):
            unlisted.append(UnlistedCommit(sha=sha, subject=message.splitlines()[0]))
    return unlisted


def commits_since_previous_release(*, repo: Path, release: str) -> list[tuple[str, str]]:
    """Each commit between the previous release commit and `release`, with its message."""
    previous: str = git(
        repo=repo, arguments=("rev-list", "-1", f"{release}^", "--", MANIFEST_FILE)
    ).strip()
    span: str = f"{previous}..{release}^" if previous else f"{release}^"
    records: str = git(repo=repo, arguments=("log", "--format=%H%x00%B%x1e", span))
    commits: list[tuple[str, str]] = []
    for record in records.split(_RECORD_END):
        sha, _, message = record.partition(_FIELD_END)
        if sha.strip():
            commits.append((sha.strip(), message.strip()))
    return commits


def releasable(*, message: str, visible: frozenset[str]) -> bool:
    """Whether Release Please lists a commit: a shown type, or any breaking change."""
    subject: re.Match[str] | None = CONVENTIONAL_SUBJECT.match(message)
    if subject is None:
        return False
    return (
        subject.group("type") in visible
        or subject.group("breaking") is not None
        or any(footer in message for footer in BREAKING_FOOTERS)
    )


def visible_types(config: dict[str, Any]) -> frozenset[str]:
    """The commit types whose changelog sections Release Please shows."""
    sections: list[dict[str, Any]] = config.get("changelog-sections", [])
    return frozenset(str(section["type"]) for section in sections if not section.get("hidden"))


def excluded_paths(config: dict[str, Any]) -> tuple[str, ...]:
    """The paths whose commits Release Please leaves out of the root package's changelog."""
    paths: list[str] = config.get("packages", {}).get(".", {}).get("exclude-paths", [])
    return tuple(f"{path.rstrip('/')}/" for path in paths)


def only_excluded(*, changed_files: str, excluded: tuple[str, ...]) -> bool:
    """Whether every changed file sits under an excluded path."""
    files: list[str] = changed_files.split()
    return bool(files) and bool(excluded) and all(path.startswith(excluded) for path in files)


def git(*, repo: Path, arguments: tuple[str, ...]) -> str:
    """The output of one git command in `repo`."""
    return subprocess.run(
        ["git", "-C", str(repo), *arguments], check=True, capture_output=True, text=True
    ).stdout
