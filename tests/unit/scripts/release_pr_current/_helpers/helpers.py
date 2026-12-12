"""Git histories with Release Please commits, and a fake gh, for the release checks' tests."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import yaml

from scripts.release_pr_current._helpers.history import release_commits, unlisted_commits

REPOSITORY_ROOT: Path = Path(__file__).resolve().parents[5]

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


# Stands in for gh in release_queue.sh's tests: answers each call from the JSON state file
# FAKE_GH_STATE, logs it to FAKE_GH_LOG, and applies --jq with jq as gh does. The release pull
# request is at its `release_position` in the merge queue, or out of it at 0.
_FAKE_GH: str = r"""
import json, os, subprocess, sys

arguments = sys.argv[1:]
command = " ".join(arguments)
with open(os.environ["FAKE_GH_LOG"], "a", encoding="utf-8") as log:
    log.write(command + "\n")
with open(os.environ["FAKE_GH_STATE"], encoding="utf-8") as handle:
    state = json.load(handle)
reply = None
if arguments[:2] == ["run", "watch"]:
    # Fails, as on a GitHub API error, for the first `watch_failures` calls.
    watches = sum(line.startswith("run watch") for line in open(os.environ["FAKE_GH_LOG"]))
    sys.exit(1 if watches <= state.get("watch_failures", 0) else 0)
if arguments[:2] == ["run", "view"]:
    # Each call reads the next of `views`, "<status> <conclusion>" or "error"; the last repeats.
    views = state["views"]
    calls = sum(line.startswith("run view") for line in open(os.environ["FAKE_GH_LOG"]))
    view = views[min(calls, len(views)) - 1]
    if view == "error":
        sys.exit(1)
    status, _, conclusion = view.partition(" ")
    reply = {"status": status, "conclusion": conclusion or None}
elif arguments[:2] == ["api", "graphql"] and "dequeuePullRequest" in command:
    reply = {"data": {"dequeuePullRequest": {"clientMutationId": None}}}
elif arguments[:2] == ["api", "graphql"] and "node(id: $id)" in command:
    reply = {"data": {"node": {"isInMergeQueue": False}}}
elif arguments[:2] == ["api", "graphql"] and "enqueuePullRequest" in command:
    reply = {"data": {"enqueuePullRequest": {"clientMutationId": None}}}
elif arguments[:2] == ["api", "graphql"] and "position" in command:
    position = state["release_position"]
    enqueuer = {"login": state["release_enqueuer"]}
    entry = {"position": position, "enqueuer": enqueuer} if position else None
    release = {"id": "release-node", "headRefOid": "release-head", "isInMergeQueue": bool(position)}
    release |= {"mergeQueueEntry": entry}
    reply = {"data": {"repository": {"pullRequest": release}}}
elif arguments[:2] == ["api", "graphql"] and "autorelease: pending" in command:
    release = {"id": "release-node", "number": state["release"]}
    release |= {"isInMergeQueue": state["release_queued"], "headRefOid": state["release_head"]}
    reply = {"data": {"repository": {"pullRequests": {"nodes": [release]}}}}
if reply is not None and "--jq" in arguments:
    filter_ = arguments[arguments.index("--jq") + 1]
    sys.stdout.write(
        subprocess.run(
            ["jq", "-r", filter_], input=json.dumps(reply), capture_output=True, text=True,
            check=True,
        ).stdout
    )
elif reply is not None:
    sys.stdout.write(json.dumps(reply))
"""


@dataclass(frozen=True)
class QueueHarness:
    """A git history, a fake gh on PATH, and the files release_queue.sh's tests read."""

    repo: Path
    bin: Path
    state: Path
    log: Path


def queue_harness(tmp_path: Path) -> QueueHarness:
    """The 0.281.0 release followed by a feat that would change it, with a fake gh and sleep."""
    harness: QueueHarness = QueueHarness(
        repo=tmp_path / "repo",
        bin=tmp_path / "bin",
        state=tmp_path / "state.json",
        log=tmp_path / "gh.log",
    )
    harness.repo.mkdir()
    harness.bin.mkdir()
    _ = build_history(
        repo=harness.repo,
        commits=(
            HistoryCommit(
                label="release_0_281",
                message="chore(main): release 0.281.0 (#1766)",
                files=(
                    (".release-please-manifest.json", '{".": "0.281.0"}'),
                    ("CHANGELOG.md", "0.281.0\n"),
                ),
            ),
            HistoryCommit(
                label="loads",
                message="feat!: loads run on a new loader (#1769)",
                files=(("src/loads.py", "loads\n"),),
            ),
        ),
    )
    for name, text in (
        ("gh", f"#!{sys.executable}\n{_FAKE_GH}"),
        ("python3", f'#!/bin/sh\nexec "{sys.executable}" "$@"\n'),
        ("sleep", "#!/bin/sh\nexit 0\n"),
    ):
        _ = (harness.bin / name).write_text(text, encoding="utf-8")
        (harness.bin / name).chmod(0o755)
    _ = harness.log.write_text("", encoding="utf-8")
    return harness


def queue_state(
    *,
    release_queued: bool = False,
    release_head: str = "release-head",
    release_position: int = 0,
    release_enqueuer: str = "auto-merge",
) -> dict[str, object]:
    """GitHub as gh sees it: release #1775, queued or not, its head, and its place in the queue."""
    return {
        "release": 1775,
        "release_queued": release_queued,
        "release_head": release_head,
        "release_position": release_position,
        "release_enqueuer": release_enqueuer,
    }


def run_queue(
    harness: QueueHarness,
    *,
    state: dict[str, object],
    arguments: tuple[str, ...],
    script: str = "release_queue.sh",
) -> subprocess.CompletedProcess[str]:
    """Run release_queue.sh, or another `script`, in the history's checkout against GitHub in
    `state`."""
    _ = harness.state.write_text(json.dumps(state), encoding="utf-8")
    return subprocess.run(
        ["bash", str(REPOSITORY_ROOT / "scripts" / script), *arguments],
        cwd=harness.repo,
        env=os.environ
        | {
            "PATH": f"{harness.bin}{os.pathsep}{os.environ['PATH']}",
            "PYTHONPATH": str(REPOSITORY_ROOT),
            "GH_TOKEN": "token",
            "GITHUB_REPOSITORY": "example/shop",
            "DELIVERY_LOGIN": "delivery",
            "GITHUB_STEP_SUMMARY": str(harness.log.with_name("summary.md")),
            "FAKE_GH_STATE": str(harness.state),
            "FAKE_GH_LOG": str(harness.log),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )


def logged(harness: QueueHarness, pattern: str) -> list[str]:
    """What each gh call matching `pattern` captured, in call order."""
    return re.findall(pattern, harness.log.read_text(encoding="utf-8"), flags=re.MULTILINE)


def commit_on(harness: QueueHarness, parent: str, message: str, *, branch: str) -> str:
    """Commit `message` on `parent` with its tree, point `branch` at it, and return its SHA."""
    sha: str = _git(
        harness.repo, ("commit-tree", f"{parent}^{{tree}}", "-p", parent, "-m", message)
    ).strip()
    _git(harness.repo, ("update-ref", f"refs/heads/{branch}", sha))
    return sha


def history_sha(harness: QueueHarness, revision: str) -> str:
    """The full SHA of `revision` in the harness's history."""
    return _git(harness.repo, ("rev-parse", revision)).strip()


def verify_concurrency(context: dict[str, Any]) -> tuple[str, bool]:
    """Verify's concurrency group and cancel-in-progress for an event in `context`.

    Evaluates verify.yml's own expressions, whose operators GitHub and Python treat alike once
    `&&`, `||` and `!` are spelled out. A missing property is falsy, as GitHub's null.
    """
    workflow: dict[str, Any] = yaml.safe_load(
        (REPOSITORY_ROOT / ".github/workflows/verify.yml").read_text(encoding="utf-8")
    )
    names: dict[str, object] = {
        "github": json.loads(
            json.dumps({"workflow": workflow["name"]} | context), object_hook=_Context
        ),
        "format": lambda template, *values: template.format(*values),
    }

    def evaluate(match: re.Match[str]) -> str:
        expression: str = re.sub(r"!(?!=)", " not ", match.group(1))
        expression = expression.replace("&&", " and ").replace("||", " or ")
        return str(eval(expression, names))  # noqa: S307 - the repository's own workflow

    concurrency: dict[str, str] = workflow["concurrency"]
    group: str = re.sub(r"\$\{\{(.*?)\}\}", evaluate, concurrency["group"], flags=re.DOTALL)
    cancel: str = re.sub(r"\$\{\{(.*?)\}\}", evaluate, concurrency["cancel-in-progress"])
    return group, cancel == "True"


class _Context(dict[str, Any]):
    """A JSON object whose keys read as attributes; an absent one reads as an empty object."""

    def __getattr__(self, name: str) -> Any:
        return self.get(name, _Context())
