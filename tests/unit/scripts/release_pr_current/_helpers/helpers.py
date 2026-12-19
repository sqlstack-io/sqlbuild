"""Git histories with Release Please commits, and a fake gh, for the release checks' tests."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from collections.abc import Callable, Mapping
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
# only after the script has waited. A pull request's queue entry was made at its `enqueued` time,
# or after the release pull request opened when it has none; null leaves it unreadable. It never
# answers gh's label search, which lags a new label.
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
elif arguments[:2] == ["pr", "list"] and "autorelease: pending" in arguments:
    release = {"number": state["release"], "headRefOid": "release-head"}
    reply = [release | {"isDraft": state["release_draft"], "createdAt": state["opened"]}]
elif arguments[:2] == ["pr", "list"]:
    reply = []
elif arguments[:2] == ["api", "graphql"] and "dequeuePullRequest" in command:
    reply = {"data": {"dequeuePullRequest": {"clientMutationId": None}}}
elif arguments[:2] == ["api", "graphql"] and "autorelease: pending" in command:
    release = {"id": "release-node", "number": state["release"]}
    release |= {"isInMergeQueue": state["release_queued"], "headRefOid": state["release_head"]}
    reply = {"data": {"repository": {"pullRequests": {"nodes": [release]}}}}
elif arguments[:2] == ["api", "graphql"] and "mergeQueue(" in command:
    if not state["merge_queue_readable"]:
        sys.exit(1)
    nodes = [{"enqueuedAt": at, "pullRequest": {"number": int(number)}}
             for number, at in state["merge_queue"].items()]
    reply = {"data": {"repository": {"mergeQueue": {"entries": {"nodes": nodes}}}}}
elif arguments[:2] == ["api", "graphql"] and "mergeQueueEntry" in command:
    number = re.search(r"number=(\d+)", command).group(1)
    enqueued = state["enqueued"].get(number, state["enqueued_by_default"])
    entry = {"enqueuedAt": enqueued} if enqueued else None
    reply = {"data": {"repository": {"pullRequest": {"mergeQueueEntry": entry}}}}
elif arguments[:2] == ["api", "graphql"]:
    number = re.search(r"number=(\d+)", command).group(1)
    remaining = state["queued"].get(number, 0)
    state["queued"][number] = max(remaining - 1, 0)
    with open(os.environ["FAKE_GH_STATE"], "w", encoding="utf-8") as handle:
        json.dump(state, handle)
    pull_request = {"id": f"PR_{number}", "isInMergeQueue": remaining > 0}
    reply = {"data": {"repository": {"pullRequest": pull_request}}}
elif arguments[0] == "api" and "--method" not in arguments and path:
    route = path.group(0)
    if "/statuses" in route:
        # Newest first: the latest Verify, then the pending one that started the attempt; none
        # on a head Release Please just refreshed.
        reply = [
            {"context": "Verify", "state": state["verify"], "created_at": state["started"],
             "description": state.get("verify_description", "")},
            {"context": "Verify", "state": "pending", "created_at": state["started"]},
        ] if state["verify"] else []
    elif "/actions/workflows/release-please.yml/runs" in route:
        reply = {"workflow_runs": state["release_please_runs"]}
    elif "/actions/runs" in route:
        reply = {"workflow_runs": state["runs"]}
    elif "/issues" in route:
        # GitHub lists issues newest first unless asked otherwise.
        numbers = sorted(map(int, state["held"]), reverse="direction=asc" not in route)
        reply = [{"number": number, "pull_request": {}} for number in numbers]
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
    release_please_runs: tuple[tuple[int, str] | tuple[int, str, str], ...],
    later_release_please_runs: tuple[tuple[int, str], ...] = (),
    held: tuple[int, ...] = (),
    queued: tuple[tuple[int, int], ...] = (),
    drafts: tuple[int, ...] = (),
    runs: tuple[Mapping[str, object], ...] = (),
    release_draft: bool = False,
    release_queued: bool = False,
    release_head: str = "release-head",
    enqueued: tuple[tuple[int, int], ...] = (),
    verify_minutes_ago: int = 5,
    verify_description: str = "",
    merge_queue: tuple[tuple[int, int], ...] | None = (),
    opened_minutes_ago: int = 30,
) -> dict[str, object]:
    """GitHub as gh sees it: release #1775, opened 30 minutes ago, and its Verify, which started
    `verify_minutes_ago`, or none for `verify=None`; Release Please runs created before it started,
    and later ones for other pushes; each pull request in `enqueued` queued that many minutes after
    the release opened, and others 20 minutes after; the merge queue's entries, each queued that
    many minutes after the release opened (negative is before), or unreadable for None; and the
    rest. The release opened `opened_minutes_ago`."""
    now: datetime = datetime.now(tz=UTC)
    opened: datetime = now - timedelta(minutes=opened_minutes_ago)
    started: datetime = now - timedelta(minutes=verify_minutes_ago)
    earlier: list[dict[str, object]] = _release_please_runs(
        release_please_runs, created_at=now - timedelta(minutes=10)
    )
    later: list[dict[str, object]] = _release_please_runs(
        later_release_please_runs, created_at=now - timedelta(minutes=1)
    )
    return {
        "release": 1775,
        "release_draft": release_draft,
        "release_queued": release_queued,
        "release_head": release_head,
        "verify": verify,
        "verify_description": verify_description,
        "merge_queue_readable": merge_queue is not None,
        "merge_queue": {
            str(number): _iso(opened + timedelta(minutes=minutes))
            for number, minutes in merge_queue or ()
        },
        "started": _iso(started),
        "opened": _iso(opened),
        "enqueued": {
            str(number): _iso(opened + timedelta(minutes=minutes)) for number, minutes in enqueued
        },
        "enqueued_by_default": _iso(opened + timedelta(minutes=20)),
        "release_please_runs": earlier + later,
        "held": [str(number) for number in held],
        "queued": {str(number): count for number, count in queued},
        "drafts": [str(number) for number in drafts],
        "runs": [dict(run) for run in runs],
    }


def _release_please_runs(
    runs: tuple[tuple[int, str] | tuple[int, str, str], ...], *, created_at: datetime
) -> list[dict[str, object]]:
    """Each run as "(id, status)", or "(id, status, head SHA)" for one on a later main."""
    return [
        {"id": run[0], "status": run[1], "created_at": _iso(created_at)}
        | dict(zip(("head_sha",), run[2:], strict=False))
        for run in runs
    ]


def _iso(moment: datetime) -> str:
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def run_freeze(
    harness: FreezeHarness,
    *,
    state: dict[str, object],
    run_id: int,
    arguments: tuple[str, ...],
    script: str = "release_freeze.sh",
    github_sha: str = "",
) -> subprocess.CompletedProcess[str]:
    """Run release_freeze.sh, or another `script`, in the history's checkout against GitHub in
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
            "GITHUB_RUN_ID": str(run_id),
            "GITHUB_SHA": github_sha,
            "GITHUB_STEP_SUMMARY": str(harness.log.with_name("summary.md")),
            "FAKE_GH_STATE": str(harness.state),
            "FAKE_GH_LOG": str(harness.log),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )


def hold_exit_code(harness: FreezeHarness, *, verify_minutes_ago: int, queued_minutes: int) -> int:
    """How hold exits for the history's releasable group, whose pull request #1769 was queued
    `queued_minutes` after the release pull request opened, under a release whose Verify started
    `verify_minutes_ago`."""
    return run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=((7, "in_progress"),),
            verify_minutes_ago=verify_minutes_ago,
            enqueued=((1769, queued_minutes),),
        ),
        run_id=8,
        arguments=("hold", history_sha(harness, "HEAD^"), history_sha(harness, "HEAD")),
    ).returncode


def logged(harness: FreezeHarness, pattern: str) -> list[str]:
    """What each gh call matching `pattern` captured, in call order."""
    return re.findall(pattern, harness.log.read_text(encoding="utf-8"), flags=re.MULTILINE)


def commit_on(harness: FreezeHarness, parent: str, message: str, *, branch: str) -> str:
    """Commit `message` on `parent` with its tree, point `branch` at it, and return its SHA."""
    sha: str = _git(
        harness.repo, ("commit-tree", f"{parent}^{{tree}}", "-p", parent, "-m", message)
    ).strip()
    _git(harness.repo, ("update-ref", f"refs/heads/{branch}", sha))
    return sha


def commit_change(harness: FreezeHarness, message: str, path: str) -> str:
    """Commit `message` on the history's HEAD changing the file `path`, and return its SHA."""
    target: Path = harness.repo / path
    target.parent.mkdir(parents=True, exist_ok=True)
    _ = target.write_text(message + "\n", encoding="utf-8")
    _ = _git(harness.repo, ("add", "-A"))
    _ = _git(harness.repo, ("commit", "-q", "-m", message))
    return history_sha(harness, "HEAD")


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


# How the release checks' wait ends, by its exit code.
_WAIT_DECISIONS: dict[int, str] = {0: "wait", 1: "build"}
_DISPATCHED: str = r"^api --method POST repos/\S+/actions/workflows/release-please.yml/dispatches"
_FREEZE_DISPATCHED: str = (
    r"^api --method POST repos/\S+/actions/workflows/release-freeze.yml/dispatches"
)
_REQUEUEING_RUN: int = 8


class ReleaseReplay:
    """A release pull request opened `minutes` ago (10 until `at` moves the clock) behind groups
    queued before it, each standing in for the history's group #1769 when it reaches hold, and the
    Release Please runs their pushes, or a Release Freeze restart, start, each checking the release
    in turn."""

    def __init__(self, harness: FreezeHarness, queued: tuple[tuple[int, int], ...]) -> None:
        self.harness: FreezeHarness = harness
        self.group: tuple[str, str] = (history_sha(harness, "HEAD^"), history_sha(harness, "HEAD"))
        self.queue: dict[int, int] = dict(queued)
        self.runs: list[int] = [100]
        self.verify: str | None = None
        self.verify_description: str = "Waiting for queued merges: #2297"
        self.minutes: int = 10
        self.merged: list[int] = []
        self.decisions: list[str] = []
        self.held: list[int] = []

    def at(self, minutes: int) -> None:
        """The clock moves to `minutes` after the release opened."""
        self.minutes = minutes

    def merge(self, number: int) -> None:
        """The group of `number` passes its last hold under the release's Verify then, merges, and
        its push starts a Release Please run; a held one stays out of the queue."""
        others: dict[int, int] = dict(self.queue)
        queued_at: int = others.pop(number)
        held: int = self._hold(((1769, queued_at), *others.items()))
        self.held.extend([number] * held)
        self.merged.extend([number] * (1 - held))
        self.queue = others
        self.runs.extend([100 + len(self.runs) + len(self.merged)] * (1 - held))

    def fail(self, number: int) -> None:
        """The group of `number` fails its checks and leaves the queue without reaching hold."""
        self.queue.pop(number)

    def late(self, number: int) -> None:
        """The group of `number`, queued 20 minutes after the release opened, reaches hold."""
        self.held.extend([number] * self._hold(((1769, 20), *self.queue.items())))

    def restart(self, _: int = 0) -> None:
        """The scheduled Release Freeze run restarts checks left waiting."""
        self._started(
            lambda: run_freeze(
                self.harness,
                state=self._state(tuple(self.queue.items())),
                run_id=_REQUEUEING_RUN,
                arguments=("restart",),
            )
        )

    def checks(self, _: int = 0) -> None:
        """The oldest Release Please run's checks wait, and that run ends, or build, and it keeps
        working until the release merges."""
        run, *later = self.runs
        waited: subprocess.CompletedProcess[str] = run_freeze(
            self.harness,
            state=freeze_state(
                verify=None,
                release_please_runs=(
                    (run, "in_progress", self.group[1]),
                    *((other, "queued", self.group[1]) for other in later),
                ),
                merge_queue=tuple(self.queue.items()),
                opened_minutes_ago=self.minutes,
            ),
            run_id=run,
            arguments=("wait",),
            github_sha=self.group[0],
        )
        built: int = waited.returncode
        self.decisions.append(_WAIT_DECISIONS[built])
        self.runs = [run] * built + later
        self.verify = "pending"
        self.verify_description = (
            self.verify_description,
            "Validating trusted release metadata and distributions",
        )[built]

    def _hold(self, merge_queue: tuple[tuple[int, int], ...]) -> int:
        """How hold exits for #1769 with `merge_queue`; when it starts Release Freeze, that
        workflow's restart runs next, one at a time however many holds started it."""
        before: int = len(logged(self.harness, _FREEZE_DISPATCHED))
        held: int = run_freeze(
            self.harness,
            state=self._state(merge_queue),
            run_id=500,
            arguments=("hold", *self.group),
        ).returncode
        started: int = min(len(logged(self.harness, _FREEZE_DISPATCHED)) - before, 1)
        (lambda: None, self.restart)[started]()
        return held

    def _state(self, merge_queue: tuple[tuple[int, int], ...]) -> dict[str, object]:
        return freeze_state(
            verify=self.verify,
            verify_description=self.verify_description,
            release_please_runs=tuple((run, "in_progress") for run in self.runs),
            merge_queue=merge_queue,
            opened_minutes_ago=self.minutes,
        )

    def _started(
        self, call: Callable[[], subprocess.CompletedProcess[str]]
    ) -> subprocess.CompletedProcess[str]:
        """Runs `call`; a Release Please run it dispatches is recorded as `start` and joins."""
        before: int = len(logged(self.harness, _DISPATCHED))
        result: subprocess.CompletedProcess[str] = call()
        started: int = len(logged(self.harness, _DISPATCHED)) - before
        self.decisions.extend(["start"] * started)
        self.runs.extend([900 + len(self.decisions)] * started)
        return result

    def late_hold(self) -> int:
        """How hold exits for a group queued 20 minutes after the release opened, once the
        release builds."""
        return run_freeze(
            self.harness,
            state=freeze_state(
                verify="pending",
                verify_description="Validating trusted release metadata and distributions",
                release_please_runs=((200, "in_progress"),),
                merge_queue=((1769, 20),),
                opened_minutes_ago=20,
            ),
            run_id=500,
            arguments=("hold", *self.group),
        ).returncode
