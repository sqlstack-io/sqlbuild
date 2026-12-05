"""Git histories with Release Please commits, and a fake gh, for the release checks' tests."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from collections.abc import Mapping
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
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


# Stands in for gh in release_freeze.sh's tests: answers each call from the JSON state file
# FAKE_GH_STATE, logs it to FAKE_GH_LOG, and applies --jq with jq as gh does. A held pull
# request answers isInMergeQueue true for its `queued` count of calls, so it leaves the queue
# only after the script has waited. It never answers gh's label search, which lags a new label.
_FAKE_GH: str = r"""
import json, os, re, subprocess, sys

arguments = sys.argv[1:]
command = " ".join(arguments)
with open(os.environ["FAKE_GH_LOG"], "a", encoding="utf-8") as log:
    log.write(command + "\n")
with open(os.environ["FAKE_GH_STATE"], encoding="utf-8") as handle:
    state = json.load(handle)
path = re.search(r"repos/\S+", command)
reply = None
if arguments[:2] == ["pr", "list"] and "autorelease: pending" in arguments:
    release = {"number": state["release"], "headRefOid": "release-head"}
    reply = [release | {"isDraft": state["release_draft"]}]
elif arguments[:2] == ["pr", "list"]:
    reply = []
elif arguments[:2] == ["api", "graphql"]:
    number = re.search(r"number=(\d+)", command).group(1)
    remaining = state["queued"].get(number, 0)
    state["queued"][number] = max(remaining - 1, 0)
    with open(os.environ["FAKE_GH_STATE"], "w", encoding="utf-8") as handle:
        json.dump(state, handle)
    reply = {"data": {"repository": {"pullRequest": {"isInMergeQueue": remaining > 0}}}}
elif arguments[0] == "api" and "--method" not in arguments and path:
    route = path.group(0)
    if "/statuses" in route:
        # Newest first: the latest Verify, then the pending one that started the attempt; none
        # on a head Release Please just refreshed.
        reply = [
            {"context": "Verify", "state": state["verify"], "created_at": state["started"]},
            {"context": "Verify", "state": "pending", "created_at": state["started"]},
        ] if state["verify"] else []
    elif "/actions/workflows/release-please.yml/runs" in route:
        reply = {"workflow_runs": state["release_please_runs"]}
    elif "/actions/runs" in route:
        reply = {"workflow_runs": state["runs"]}
    elif "/issues" in route:
        reply = [{"number": int(number), "pull_request": {}} for number in state["held"]]
    elif re.search(r"/pulls/\d+$", route):
        number = route.rsplit("/", 1)[1]
        reply = {"head": {"sha": f"head-{number}"}, "draft": number in state["drafts"]}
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
class FreezeHarness:
    """A git history, a fake gh on PATH, and the files release_freeze.sh's tests read."""

    repo: Path
    bin: Path
    state: Path
    log: Path


def freeze_harness(tmp_path: Path) -> FreezeHarness:
    """The 0.281.0 release followed by a feat that would change it, with a fake gh and sleep."""
    harness: FreezeHarness = FreezeHarness(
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


def freeze_state(
    *,
    verify: str | None,
    release_please_runs: tuple[tuple[int, str], ...],
    held: tuple[int, ...] = (),
    queued: tuple[tuple[int, int], ...] = (),
    drafts: tuple[int, ...] = (),
    runs: tuple[Mapping[str, object], ...] = (),
    release_draft: bool = False,
) -> dict[str, object]:
    """GitHub as gh sees it: release #1775's Verify, which started 5 minutes ago, or none for
    `verify=None`, and the rest."""
    started: datetime = datetime.now(tz=UTC) - timedelta(minutes=5)
    return {
        "release": 1775,
        "release_draft": release_draft,
        "verify": verify,
        "started": started.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "release_please_runs": [
            {"id": run_id, "status": status} for run_id, status in release_please_runs
        ],
        "held": [str(number) for number in held],
        "queued": {str(number): count for number, count in queued},
        "drafts": [str(number) for number in drafts],
        "runs": [dict(run) for run in runs],
    }


def run_freeze(
    harness: FreezeHarness, *, state: dict[str, object], run_id: int, arguments: tuple[str, ...]
) -> subprocess.CompletedProcess[str]:
    """Run release_freeze.sh in the history's checkout against GitHub in `state`."""
    _ = harness.state.write_text(json.dumps(state), encoding="utf-8")
    return subprocess.run(
        ["bash", str(REPOSITORY_ROOT / "scripts/release_freeze.sh"), *arguments],
        cwd=harness.repo,
        env=os.environ
        | {
            "PATH": f"{harness.bin}{os.pathsep}{os.environ['PATH']}",
            "PYTHONPATH": str(REPOSITORY_ROOT),
            "GH_TOKEN": "token",
            "GITHUB_REPOSITORY": "example/shop",
            "GITHUB_RUN_ID": str(run_id),
            "GITHUB_STEP_SUMMARY": str(harness.log.with_name("summary.md")),
            "FAKE_GH_STATE": str(harness.state),
            "FAKE_GH_LOG": str(harness.log),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )


def logged(harness: FreezeHarness, pattern: str) -> list[str]:
    """What each gh call matching `pattern` captured, in call order."""
    return re.findall(pattern, harness.log.read_text(encoding="utf-8"), flags=re.MULTILINE)


def history_sha(harness: FreezeHarness, revision: str) -> str:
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
