"""Build a git history with Release Please commits for the freshness check's tests."""

from __future__ import annotations

import json
import subprocess
from dataclasses import dataclass
from pathlib import Path

from scripts.release_pr_current._helpers.history import release_commits, unlisted_commits

CONFIG: str = json.dumps(
    {
        "changelog-sections": [
            {"type": "feat", "section": "Features"},
            {"type": "perf", "section": "Performance Improvements"},
            {"type": "docs", "section": "Documentation", "hidden": True},
        ],
        "packages": {".": {"exclude-paths": ["website"]}},
    }
)


@dataclass(frozen=True)
class HistoryCommit:
    """One commit: a label later files refer to as `<label>`, its message, and its files."""

    label: str
    message: str
    files: tuple[tuple[str, str], ...]


def release_commit(*listed: str) -> HistoryCommit:
    """The 0.280.0 release commit, whose changelog links the commits labelled `listed`."""
    links: str = "".join(f"* ([<{label}>])\n" for label in listed)
    return HistoryCommit(
        label="release_0_280",
        message="chore(main): release 0.280.0 (#1743)",
        files=(
            (".release-please-manifest.json", '{".": "0.280.0"}'),
            ("CHANGELOG.md", f"{links}0.279.0\n"),
        ),
    )


def build_history(*, repo: Path, commits: tuple[HistoryCommit, ...]) -> dict[str, str]:
    """Commit each entry in order and return each label's full SHA."""
    _git(repo, ("init", "-q", "-b", "main"))
    _ = (repo / "release-please-config.json").write_text(CONFIG, encoding="utf-8")
    shas: dict[str, str] = {}
    for commit in commits:
        for path, text in commit.files:
            target: Path = repo / path
            target.parent.mkdir(parents=True, exist_ok=True)
            _ = target.write_text(_with_shas(text, shas), encoding="utf-8")
        _git(repo, ("add", "-A"))
        _git(repo, ("commit", "-q", "--allow-empty", "-m", commit.message))
        shas[commit.label] = _git(repo, ("rev-parse", "HEAD")).strip()
    return shas


def unlisted_shas(*, repo: Path, base: str, head: str) -> list[str]:
    """Every unlisted commit's SHA across the release commits in `base..head`, sorted."""
    shas: list[str] = []
    for release in release_commits(repo=repo, base=base, head=head):
        shas.extend(commit.sha for commit in unlisted_commits(repo=repo, release=release))
    return sorted(shas)


def _with_shas(text: str, shas: dict[str, str]) -> str:
    for label, sha in shas.items():
        text = text.replace(f"<{label}>", sha)
    return text


def _git(repo: Path, arguments: tuple[str, ...]) -> str:
    return subprocess.run(
        [
            "git",
            "-C",
            str(repo),
            "-c",
            "user.name=Release Bot",
            "-c",
            "user.email=bot@example.com",
            *arguments,
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
