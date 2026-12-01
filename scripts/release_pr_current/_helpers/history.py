"""Release commits in a merge group, and the releasable commits each one's changelog leaves out."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import Any

from scripts.release_pr_current.constants import (
    CHANGELOG_FILE,
    CONFIG_FILE,
    CONVENTIONAL_SUBJECT,
    LISTED_FOOTER,
    MANIFEST_FILE,
)
from scripts.release_pr_current.models import UnlistedCommit

_FIELD_END: str = "\x00"
_RECORD_END: str = "\x1e"


def release_commits(*, repo: Path, base: str, head: str) -> list[str]:
    """The release commits in `base..head`, oldest first."""
    candidates: str = git(
        repo=repo, arguments=("rev-list", "--reverse", f"{base}..{head}", "--", MANIFEST_FILE)
    )
    return [sha for sha in candidates.split() if is_release(repo=repo, sha=sha)]


def is_release(*, repo: Path, sha: str) -> bool:
    """Whether a commit that edits the manifest is a release: it also writes the changelog."""
    return CHANGELOG_FILE in changed_files(repo=repo, sha=sha)


def changed_files(*, repo: Path, sha: str) -> list[str]:
    """The paths a commit changes."""
    return git(
        repo=repo, arguments=("diff-tree", "--no-commit-id", "--name-only", "-r", sha)
    ).splitlines()


def unlisted_commits(*, repo: Path, release: str) -> list[UnlistedCommit]:
    """The releasable commits since the previous release that `release`'s changelog omits."""
    config: dict[str, Any] = json.loads((repo / CONFIG_FILE).read_text(encoding="utf-8"))
    visible: frozenset[str] = visible_types(config)
    excluded: tuple[str, ...] = excluded_paths(config)
    listed: str = git(repo=repo, arguments=("show", "--format=", release, "--", CHANGELOG_FILE))
    unlisted: list[UnlistedCommit] = []
    for sha, message in commits_since_previous_release(repo=repo, release=release):
        if (
            releasable(message=message, visible=visible)
            and not only_excluded(files=changed_files(repo=repo, sha=sha), excluded=excluded)
            and sha not in listed
        ):
            unlisted.append(UnlistedCommit(sha=sha, subject=message.splitlines()[0]))
    return unlisted


def landing_commits(*, repo: Path, base: str, head: str) -> list[UnlistedCommit]:
    """The releasable commits in `base..head` that the open release pull request omits."""
    # A range holding a release lists what lands with it; the freshness check enforces that.
    if release_commits(repo=repo, base=base, head=head):
        return []
    config: dict[str, Any] = json.loads((repo / CONFIG_FILE).read_text(encoding="utf-8"))
    visible: frozenset[str] = visible_types(config)
    excluded: tuple[str, ...] = excluded_paths(config)
    return [
        UnlistedCommit(sha=sha, subject=message.splitlines()[0])
        for sha, message in reversed(commit_messages(repo=repo, span=f"{base}..{head}"))
        if releasable(message=message, visible=visible)
        and not only_excluded(files=changed_files(repo=repo, sha=sha), excluded=excluded)
    ]


def commits_since_previous_release(*, repo: Path, release: str) -> list[tuple[str, str]]:
    """Each commit between the previous release commit and `release`, with its message."""
    manifest_edits: str = git(repo=repo, arguments=("rev-list", f"{release}^", "--", MANIFEST_FILE))
    previous: str = next(
        (sha for sha in manifest_edits.split() if is_release(repo=repo, sha=sha)), ""
    )
    return commit_messages(repo=repo, span=f"{previous}..{release}^" if previous else f"{release}^")


def commit_messages(*, repo: Path, span: str) -> list[tuple[str, str]]:
    """Each commit in `span`, newest first, with its message."""
    records: str = git(repo=repo, arguments=("log", "--format=%H%x00%B%x1e", span))
    commits: list[tuple[str, str]] = []
    for record in records.split(_RECORD_END):
        sha, _, message = record.partition(_FIELD_END)
        if sha.strip():
            commits.append((sha.strip(), message.strip()))
    return commits


def releasable(*, message: str, visible: frozenset[str]) -> bool:
    """Whether Release Please lists a commit: a shown type, a breaking change, or Release-As."""
    subject: re.Match[str] | None = CONVENTIONAL_SUBJECT.match(message)
    if subject is None:
        return False
    return (
        subject.group("type") in visible
        or subject.group("breaking") is not None
        or LISTED_FOOTER.search(message) is not None
    )


def visible_types(config: dict[str, Any]) -> frozenset[str]:
    """The commit types whose changelog sections Release Please shows."""
    sections: list[dict[str, Any]] = config.get("changelog-sections", [])
    return frozenset(str(section["type"]) for section in sections if not section.get("hidden"))


def excluded_paths(config: dict[str, Any]) -> tuple[str, ...]:
    """The paths whose commits Release Please leaves out of the root package's changelog."""
    paths: list[str] = config.get("packages", {}).get(".", {}).get("exclude-paths", [])
    return tuple(f"{path.rstrip('/')}/" for path in paths)


def only_excluded(*, files: list[str], excluded: tuple[str, ...]) -> bool:
    """Whether a commit changes files and all of them sit under an excluded path."""
    return bool(files) and bool(excluded) and all(path.startswith(excluded) for path in files)


def git(*, repo: Path, arguments: tuple[str, ...]) -> str:
    """The output of one git command in `repo`."""
    return subprocess.run(
        ["git", "-C", str(repo), *arguments], check=True, capture_output=True, text=True
    ).stdout
