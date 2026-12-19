import subprocess
from collections.abc import Callable
from itertools import product
from pathlib import Path

import pytest

from tests.unit.scripts.release_pr_current._helpers._test_types import (
    AheadOfReleaseTestCase,
    DequeueTestCase,
    DraftReleaseHoldTestCase,
    FreezeSequenceTestCase,
    GroupQueueTimeTestCase,
    HeldGroupTestCase,
    HiddenWheelChangeTestCase,
    PendingAttemptTestCase,
    QueuedBeforeReleaseTestCase,
    QueueWaitTestCase,
    RefreshedReleaseTestCase,
    ReleaseReplayTestCase,
    RequeueOrderTestCase,
    RequeueTestCase,
    RestartTestCase,
    VerifyConcurrencyTestCase,
    WaitingRequeueTestCase,
    WaitingVerifyTestCase,
    WatchRunTestCase,
)
from tests.unit.scripts.release_pr_current._helpers.helpers import (
    FreezeHarness,
    ReleaseReplay,
    commit_change,
    commit_on,
    freeze_harness,
    freeze_state,
    history_sha,
    hold_exit_code,
    logged,
    run_freeze,
    verify_concurrency,
)

_LABELLED: str = r"^api --method POST repos/\S+/issues/(\d+)/labels"
_CANCELLED: str = r"^api --method POST repos/\S+/actions/runs/(\d+)/cancel"
_REQUEUED: str = r"^pr merge (\d+) .*--auto --squash --match-head-commit (\S+)"
_UNLABELLED: str = r"^pr edit (\d+) .*--remove-label release-freeze"
_DEQUEUED: str = r"dequeuePullRequest\(input: \{id: \$id\}\)"
_LEFT_QUEUE: str = (
    r"^api graphql -f id=PR_(\d+) -f query=mutation\(\$id: ID!\) \{ dequeuePullRequest"
)
_DISPATCHED: str = r"^api --method POST repos/\S+/actions/workflows/release-please.yml/dispatches"
_WAITING: str = "Waiting for queued merges: #2297"
_RELEASE_PLEASE_RUN: int = 7
_REQUEUEING_RUN: int = 8
# Stand-ins for the held group's commit and its base, which the test reads from the history.
_GROUP: str = "<group>"
_BASE: str = "<base>"


@pytest.mark.parametrize(
    "test_case",
    [
        FreezeSequenceTestCase(
            description="Version Guard holds a group, the build is cancelled, Release Please requeues",
            group_runs=(
                (500, "merge_group", _GROUP, "in_progress"),
                (501, "merge_group", _GROUP, "in_progress"),
                (502, "merge_group", _GROUP, "completed"),
                (503, "push", _GROUP, "in_progress"),
                (504, "merge_group", _BASE, "queued"),
            ),
            caller_run=500,
            expected_cancelled=("501",),
            expected_requeued=(("1769", "head-1769"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cancelled_release_attempt_when_requeueing_then_the_held_group_restarts_at_once(
    tmp_path: Path, test_case: FreezeSequenceTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    shas: dict[str, str] = {
        _BASE: history_sha(harness, "HEAD^"),
        _GROUP: history_sha(harness, "HEAD"),
    }
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            queued=((1769, 1),),
            runs=tuple(
                {"id": run_id, "event": event, "head_sha": shas[sha], "status": status}
                for run_id, event, sha, status in test_case.group_runs
            ),
        ),
        run_id=test_case.caller_run,
        arguments=("hold", shas[_BASE], shas[_GROUP]),
    )
    assert held.returncode == 1, held.stdout + held.stderr
    assert logged(harness, _LABELLED) == ["1769"]
    # Out of the queue at once: GitHub drops a failed entry only once those ahead of it resolve.
    assert logged(harness, _LEFT_QUEUE) == ["1769"]
    assert tuple(logged(harness, _CANCELLED)) == test_case.expected_cancelled

    # The build is cancelled: its Verify stays pending, no Release Please run but the requeueing
    # one is working, and the held group is still on its way out of the queue.
    requeued: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=(
                (_RELEASE_PLEASE_RUN, "completed"),
                (_REQUEUEING_RUN, "in_progress"),
            ),
            held=(1769,),
            queued=((1769, 2),),
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("requeue",),
    )
    assert requeued.returncode == 0, requeued.stdout + requeued.stderr
    assert tuple(logged(harness, _REQUEUED)) == test_case.expected_requeued
    assert logged(harness, _UNLABELLED) == ["1769"]

    # The requeued group reuses the held group's gh-readonly-queue ref on the same base, yet its
    # Verify starts without waiting for the held group's.
    ref: str = f"refs/heads/gh-readonly-queue/main/pr-1769-{shas[_BASE]}"
    held_run: tuple[str, bool] = verify_concurrency(
        {
            "event_name": "merge_group",
            "ref": ref,
            "event": {"merge_group": {"head_ref": ref, "head_sha": shas[_GROUP]}},
        }
    )
    requeued_run: tuple[str, bool] = verify_concurrency(
        {
            "event_name": "merge_group",
            "ref": ref,
            "event": {"merge_group": {"head_ref": ref, "head_sha": "f" * 40}},
        }
    )
    assert held_run[0] != requeued_run[0]
    assert (held_run[1], requeued_run[1]) == (False, False)


@pytest.mark.parametrize(
    "test_case",
    [
        DraftReleaseHoldTestCase(
            description="a ready release pull request holds a releasable group",
            release_draft=False,
            expected_exit_code=1,
            expected_labelled=("1769",),
        ),
        DraftReleaseHoldTestCase(
            description="a draft release pull request lets a releasable group merge",
            release_draft=True,
            expected_exit_code=0,
            expected_labelled=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_releasable_group_when_the_release_is_a_draft_then_main_keeps_merging(
    tmp_path: Path, test_case: DraftReleaseHoldTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    result: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            release_draft=test_case.release_draft,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("hold", history_sha(harness, "HEAD^"), history_sha(harness, "HEAD")),
    )
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    # Letting the group through because GitHub could not tell is not the draft rule.
    assert "Could not tell" not in result.stdout + result.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled


@pytest.mark.parametrize(
    "test_case",
    [
        HiddenWheelChangeTestCase(
            description="a test commit that changes the package is held",
            message="test: cover loads in the package (#1770)",
            path="src/loads_fixture.py",
            expected_exit_code=1,
            expected_labelled=("1770",),
        ),
        HiddenWheelChangeTestCase(
            description="a test commit that changes only unit tests keeps merging",
            message="test: cover loads (#1770)",
            path="tests/unit/test_loads.py",
            expected_exit_code=0,
            expected_labelled=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_change_left_out_of_the_changelog_when_holding_then_it_waits_only_if_a_wheel_reads_it(
    tmp_path: Path, test_case: HiddenWheelChangeTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    base: str = history_sha(harness, "HEAD")
    head: str = commit_change(harness, test_case.message, test_case.path)
    result: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending", release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),)
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("hold", base, head),
    )
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled


@pytest.mark.parametrize(
    "test_case",
    [
        QueuedBeforeReleaseTestCase(
            description="groups queued before the release opened are held under every refresh",
            queued_minutes=(-25, -10, -1),
            refreshes=(8, 5, 2),
            expected_let_through=0,
            expected_held=9,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_releasable_groups_when_holding_under_a_refreshing_release_then_each_waits_however_early_it_was_queued(
    tmp_path: Path, test_case: QueuedBeforeReleaseTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    exit_codes: list[int] = [
        hold_exit_code(harness, verify_minutes_ago=refresh, queued_minutes=minutes)
        for refresh, minutes in product(test_case.refreshes, test_case.queued_minutes)
    ]
    assert (exit_codes.count(0), exit_codes.count(1)) == (
        test_case.expected_let_through,
        test_case.expected_held,
    ), test_case.description
    assert len(logged(harness, _LABELLED)) == test_case.expected_held, test_case.description
    assert "mergeQueueEntry" not in harness.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        GroupQueueTimeTestCase(
            description="a group whose pull requests were all queued before the release is held",
            enqueued=((1769, -5), (1770, -1)),
            expected_labelled=("1769", "1770"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_queued_before_the_release_opened_when_holding_then_it_is_held_without_reading_queue_times(
    tmp_path: Path, test_case: GroupQueueTimeTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    head: str = commit_on(
        harness, history_sha(harness, "HEAD"), "feat: count stock (#1770)", branch="group"
    )
    result: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            enqueued=test_case.enqueued,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("hold", history_sha(harness, "HEAD^"), head),
    )
    assert result.returncode == 1, test_case.description + result.stdout + result.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled, test_case.description
    assert "mergeQueueEntry" not in harness.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        RequeueOrderTestCase(
            description="held pull requests return oldest first",
            held=(1769, 1985, 1771),
            expected_requeued=("1769", "1771", "1985"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_several_held_pull_requests_when_requeueing_then_the_oldest_returns_first(
    tmp_path: Path, test_case: RequeueOrderTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    result: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="failure",
            release_please_runs=((_REQUEUEING_RUN, "in_progress", ""),),
            held=test_case.held,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("requeue",),
    )
    assert result.returncode == 0, test_case.description + result.stdout + result.stderr
    requeued: tuple[str, ...] = tuple(number for number, _ in logged(harness, _REQUEUED))
    assert requeued == test_case.expected_requeued, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        VerifyConcurrencyTestCase(
            description="a push to a pull request cancels its older run",
            first={
                "event_name": "pull_request",
                "ref": "refs/pull/1774/merge",
                "event": {"action": "synchronize"},
            },
            second={
                "event_name": "pull_request",
                "ref": "refs/pull/1774/merge",
                "event": {"action": "synchronize"},
            },
            expected_same_group=True,
            expected_cancel_in_progress=True,
        ),
        VerifyConcurrencyTestCase(
            description="a label change other than full-verify runs on its own",
            first={
                "event_name": "pull_request",
                "ref": "refs/pull/1774/merge",
                "event": {"action": "synchronize"},
            },
            second={
                "event_name": "pull_request",
                "ref": "refs/pull/1774/merge",
                "run_id": 702,
                "event": {"action": "labeled", "label": {"name": "release-freeze"}},
            },
            expected_same_group=False,
            expected_cancel_in_progress=True,
        ),
        VerifyConcurrencyTestCase(
            description="two queued merge groups never cancel each other",
            first={
                "event_name": "merge_group",
                "ref": "refs/heads/gh-readonly-queue/main/pr-1-a",
                "event": {
                    "merge_group": {
                        "head_ref": "refs/heads/gh-readonly-queue/main/pr-1-a",
                        "head_sha": "a" * 40,
                    }
                },
            },
            second={
                "event_name": "merge_group",
                "ref": "refs/heads/gh-readonly-queue/main/pr-2-b",
                "event": {
                    "merge_group": {
                        "head_ref": "refs/heads/gh-readonly-queue/main/pr-2-b",
                        "head_sha": "b" * 40,
                    }
                },
            },
            expected_same_group=False,
            expected_cancel_in_progress=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_verify_runs_when_grouping_then_only_a_pull_requests_newer_push_cancels(
    test_case: VerifyConcurrencyTestCase,
) -> None:
    first: tuple[str, bool] = verify_concurrency(test_case.first)
    second: tuple[str, bool] = verify_concurrency(test_case.second)
    assert (first[0] == second[0]) == test_case.expected_same_group
    assert second[1] is test_case.expected_cancel_in_progress


@pytest.mark.parametrize(
    "test_case",
    [
        RequeueTestCase(
            verify="success",
            description="passed release checks keep the attempt live with no run working",
            release_please_runs=(
                (_RELEASE_PLEASE_RUN, "completed"),
                (_REQUEUEING_RUN, "in_progress"),
            ),
            queued=(),
            drafts=(),
            expected_requeued=(),
            expected_unlabelled=(),
        ),
        RequeueTestCase(
            verify="pending",
            description="a Release Please run still working keeps the attempt live",
            release_please_runs=(
                (_RELEASE_PLEASE_RUN, "in_progress"),
                (_REQUEUEING_RUN, "in_progress"),
            ),
            queued=(),
            drafts=(),
            expected_requeued=(),
            expected_unlabelled=(),
        ),
        RequeueTestCase(
            verify="failure",
            description="failed release checks requeue from their own run while it still works",
            release_please_runs=((_REQUEUEING_RUN, "in_progress"),),
            queued=(),
            drafts=(),
            expected_requeued=("1769",),
            expected_unlabelled=("1769",),
        ),
        RequeueTestCase(
            verify="pending",
            description="a pull request that never leaves the queue stays held",
            release_please_runs=(
                (_RELEASE_PLEASE_RUN, "completed"),
                (_REQUEUEING_RUN, "in_progress"),
            ),
            queued=((1769, 99),),
            drafts=(),
            expected_requeued=(),
            expected_unlabelled=(),
        ),
        RequeueTestCase(
            verify="pending",
            description="a draft loses its label without going back in the queue",
            release_please_runs=(
                (_RELEASE_PLEASE_RUN, "completed"),
                (_REQUEUEING_RUN, "in_progress"),
            ),
            queued=(),
            drafts=(1769,),
            expected_requeued=(),
            expected_unlabelled=("1769",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_held_pull_request_when_requeueing_then_only_one_out_of_the_queue_returns(
    tmp_path: Path, test_case: RequeueTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    result: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify=test_case.verify,
            release_please_runs=test_case.release_please_runs,
            held=(1769,),
            queued=test_case.queued,
            drafts=test_case.drafts,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("requeue",),
    )
    assert result.returncode == 0, result.stdout + result.stderr
    assert tuple(number for number, _ in logged(harness, _REQUEUED)) == test_case.expected_requeued
    assert tuple(logged(harness, _UNLABELLED)) == test_case.expected_unlabelled


@pytest.mark.parametrize(
    "test_case",
    [
        RefreshedReleaseTestCase(
            description="the refreshing run still working keeps its attempt live before Verify",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            expected_hold_exit_code=1,
            expected_labelled=("1769",),
            expected_requeued=(),
        ),
        RefreshedReleaseTestCase(
            description="no Release Please run working means no attempt",
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_hold_exit_code=0,
            expected_labelled=(),
            expected_requeued=("1769",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_refreshed_release_head_without_verify_when_holding_and_requeueing_then_the_running_refresh_counts(
    tmp_path: Path, test_case: RefreshedReleaseTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(verify=None, release_please_runs=test_case.release_please_runs),
        run_id=500,
        arguments=("hold", history_sha(harness, "HEAD^"), history_sha(harness, "HEAD")),
    )
    assert held.returncode == test_case.expected_hold_exit_code, held.stdout + held.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled

    # The refreshing run's own requeue step, before its checks job posts Verify.
    requeued: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify=None, release_please_runs=test_case.release_please_runs, held=(1769,)
        ),
        run_id=_RELEASE_PLEASE_RUN,
        arguments=("requeue",),
    )
    assert requeued.returncode == 0, requeued.stdout + requeued.stderr
    assert tuple(number for number, _ in logged(harness, _REQUEUED)) == test_case.expected_requeued


@pytest.mark.parametrize(
    "test_case",
    [
        DequeueTestCase(
            description="built before a feat whose run was cancelled as superseded",
            release_queued=True,
            built_on="HEAD^",
            release_head="release",
            expected_dequeued=True,
        ),
        DequeueTestCase(
            description="built on every commit that changes the release",
            release_queued=True,
            built_on="HEAD",
            release_head="release",
            expected_dequeued=False,
        ),
        DequeueTestCase(
            description="not in the merge queue",
            release_queued=False,
            built_on="HEAD^",
            release_head="release",
            expected_dequeued=False,
        ),
        DequeueTestCase(
            description="built on a commit that can't be read",
            release_queued=True,
            built_on="HEAD",
            release_head="f" * 40,
            expected_dequeued=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_push_of_only_a_ci_commit_when_dequeueing_then_the_release_leaves_the_queue_if_it_misses_a_change(
    tmp_path: Path, test_case: DequeueTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    release: str = commit_on(
        harness,
        history_sha(harness, test_case.built_on),
        "chore(main): release 0.282.0",
        branch="release",
    )
    _ = commit_on(harness, release, "chore: refresh release lockfiles", branch="release")
    # The push this run is for lands only a ci commit, which never changes the release.
    head: str = commit_on(
        harness, history_sha(harness, "HEAD"), "ci: cache builds (#1780)", branch="main"
    )
    dequeued: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="success",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            release_queued=test_case.release_queued,
            release_head=test_case.release_head,
        ),
        run_id=_RELEASE_PLEASE_RUN,
        arguments=("dequeue", head),
    )
    assert dequeued.returncode == 0, dequeued.stdout + dequeued.stderr
    assert len(logged(harness, _DEQUEUED)) == int(test_case.expected_dequeued)


@pytest.mark.parametrize(
    "test_case",
    [
        PendingAttemptTestCase(
            description="a cancelled attempt's pending Verify and a later run for another push",
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            later_release_please_runs=((_REQUEUEING_RUN, "in_progress"),),
            expected_exit_code=0,
            expected_labelled=(),
        ),
        PendingAttemptTestCase(
            description="the run that started the checks still working",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            later_release_please_runs=((_REQUEUEING_RUN, "in_progress"),),
            expected_exit_code=1,
            expected_labelled=("1769",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_pending_verify_when_holding_then_only_a_run_older_than_the_checks_keeps_it_live(
    tmp_path: Path, test_case: PendingAttemptTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=test_case.release_please_runs,
            later_release_please_runs=test_case.later_release_please_runs,
        ),
        run_id=500,
        arguments=("hold", history_sha(harness, "HEAD^"), history_sha(harness, "HEAD")),
    )
    assert held.returncode == test_case.expected_exit_code, held.stdout + held.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled


@pytest.mark.parametrize(
    "test_case",
    [
        WatchRunTestCase(
            description="a 502 while the run is still going, then it passes",
            watch_failures=1,
            views=("in_progress", "completed success"),
            expected_exit_code=0,
            expected_watches=2,
        ),
        WatchRunTestCase(
            description="a 502 on a run that had already passed",
            watch_failures=1,
            views=("completed success",),
            expected_exit_code=0,
            expected_watches=1,
        ),
        WatchRunTestCase(
            description="the run failed",
            watch_failures=1,
            views=("completed failure",),
            expected_exit_code=1,
            expected_watches=1,
        ),
        WatchRunTestCase(
            description="the run's state can't be read, then it failed",
            watch_failures=2,
            views=("error", "completed failure"),
            expected_exit_code=1,
            expected_watches=2,
        ),
        WatchRunTestCase(
            description="the run never finishes",
            watch_failures=0,
            views=("in_progress",),
            expected_exit_code=1,
            expected_watches=20,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_watch_that_stops_early_when_watching_a_run_then_its_own_conclusion_decides(
    tmp_path: Path, test_case: WatchRunTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    state: dict[str, object] = {"watch_failures": test_case.watch_failures}
    state["views"] = list(test_case.views)
    watched: subprocess.CompletedProcess[str] = run_freeze(
        harness, state=state, run_id=500, arguments=("900",), script="watch_workflow_run.sh"
    )
    assert watched.returncode == test_case.expected_exit_code, watched.stdout + watched.stderr
    assert len(logged(harness, r"^run watch 900 ")) == test_case.expected_watches


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])


@pytest.mark.parametrize(
    "test_case",
    [
        AheadOfReleaseTestCase(
            description="a feat and a perf queued ahead of the release leave the queue",
            ahead=("perf: a load streams its rows (#1985)",),
            base=0,
            queued=((1769, 2), (1780, 2), (1985, 2)),
            expected_held=("1769", "1985"),
        ),
        AheadOfReleaseTestCase(
            description="the pull requests ahead leave the queue when the group's base is the release's parent",
            ahead=("perf: a load streams its rows (#1985)",),
            base=-1,
            queued=((1769, 2), (1780, 2), (1985, 2)),
            expected_held=("1769", "1985"),
        ),
        AheadOfReleaseTestCase(
            description="a pull request that has since left the queue is not held",
            ahead=("perf: a load streams its rows (#1985)",),
            base=-1,
            queued=((1769, 2), (1985, 0)),
            expected_held=("1769",),
        ),
        AheadOfReleaseTestCase(
            description="a ci commit queued ahead of the release stays queued",
            ahead=("ci: cache builds (#1780)",),
            base=0,
            queued=((1769, 2), (1780, 2), (1985, 2)),
            expected_held=("1769",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_releasable_pull_requests_queued_ahead_of_the_release_when_its_group_holds_then_they_leave_the_queue(
    tmp_path: Path, test_case: AheadOfReleaseTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    # The release's merge group: main, then #1769's feat and the pull requests ahead, then the
    # release, whose changelog lists none of them, so "Release PR is current" fails it.
    main: str = history_sha(harness, "HEAD^")
    group: list[str] = [main, history_sha(harness, "HEAD")]
    for message in test_case.ahead:
        group.append(commit_on(harness, group[-1], message, branch="queue"))
    base: str = group[test_case.base]
    head: str = commit_on(
        harness, group[-1], "chore(main): release 0.282.0 (#1775)", branch="queue"
    )
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="success",
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            release_queued=True,
            queued=test_case.queued,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("hold", base, head, main),
    )
    assert held.returncode == 0, held.stdout + held.stderr
    assert tuple(sorted(logged(harness, _LABELLED))) == test_case.expected_held
    assert tuple(sorted(logged(harness, _LEFT_QUEUE))) == test_case.expected_held


@pytest.mark.parametrize(
    "test_case",
    [
        HeldGroupTestCase(
            description="a ci pull request ahead of the held one stays queued",
            ahead="ci: cache builds (#1780)",
            expected_labelled=("1780", "1781"),
            expected_left_queue=("1781",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_held_group_with_a_pull_request_ahead_when_holding_then_only_its_own_leaves_the_queue(
    tmp_path: Path, test_case: HeldGroupTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    base: str = history_sha(harness, "HEAD")
    ahead: str = commit_on(harness, base, test_case.ahead, branch="queue")
    head: str = commit_on(harness, ahead, "feat: loads report their rows (#1781)", branch="queue")
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            queued=((1780, 1), (1781, 1)),
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("hold", base, head),
    )
    assert held.returncode == 1, held.stdout + held.stderr
    assert tuple(sorted(logged(harness, _LABELLED))) == test_case.expected_labelled
    assert tuple(logged(harness, _LEFT_QUEUE)) == test_case.expected_left_queue


@pytest.mark.parametrize(
    "test_case",
    [
        QueueWaitTestCase(
            description="groups queued before the release opened are waited for",
            merge_queue=((2297, -40), (2300, -35), (2310, 5)),
            opened_minutes_ago=30,
            release_please_runs=(),
            expected_exit_code=0,
            expected_stdout="#2297 #2300",
            expected_reason="",
        ),
        QueueWaitTestCase(
            description="only groups queued after the release opened: build now",
            merge_queue=((2310, 5),),
            opened_minutes_ago=30,
            release_please_runs=((_REQUEUEING_RUN, "in_progress", ""),),
            expected_exit_code=1,
            expected_stdout="",
            expected_reason="No pull request queued before release pull request #1775",
        ),
        QueueWaitTestCase(
            description="a later run for a change to the release: wait for it to refresh it",
            merge_queue=(),
            opened_minutes_ago=30,
            release_please_runs=((_REQUEUEING_RUN, "in_progress", ""), (9, "queued", "feat")),
            expected_exit_code=0,
            expected_stdout="Release Please run 9",
            expected_reason="",
        ),
        QueueWaitTestCase(
            description="a later run for only a docs change: build now",
            merge_queue=(),
            opened_minutes_ago=30,
            release_please_runs=((_REQUEUEING_RUN, "in_progress", ""), (9, "queued", "docs")),
            expected_exit_code=1,
            expected_stdout="",
            expected_reason="No pull request queued before release pull request #1775",
        ),
        QueueWaitTestCase(
            description="the wait reaches its 90-minute cap: build now and say why",
            merge_queue=((2297, -40),),
            opened_minutes_ago=95,
            release_please_runs=((9, "queued", "feat"),),
            expected_exit_code=1,
            expected_stdout="",
            expected_reason="RELEASE_WAIT_MINUTES (90)",
        ),
        QueueWaitTestCase(
            description="an unreadable queue never stops the release",
            merge_queue=None,
            opened_minutes_ago=30,
            release_please_runs=(),
            expected_exit_code=1,
            expected_stdout="::warning::Could not read the merge queue; building without waiting"
            " for queued merges",
            expected_reason="Could not read the merge queue",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_merge_queue_when_the_release_checks_ask_to_wait_then_they_wait_only_for_earlier_groups_and_at_most_the_cap(
    tmp_path: Path, test_case: QueueWaitTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    # This run's Release Please built the release on the 0.281.0 commit; main then gained the
    # feat, or a docs commit on that 0.281.0 commit.
    heads: dict[str, str] = {
        "feat": history_sha(harness, "HEAD"),
        "docs": commit_on(harness, "HEAD^", "docs: say how to load", branch="docs"),
        "": "",
    }
    waited: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify=None,
            release_please_runs=tuple(
                (run_id, status, heads[label])
                for run_id, status, label in test_case.release_please_runs
            ),
            merge_queue=test_case.merge_queue,
            opened_minutes_ago=test_case.opened_minutes_ago,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("wait",),
        github_sha=history_sha(harness, "HEAD^"),
    )
    assert waited.returncode == test_case.expected_exit_code, waited.stdout + waited.stderr
    assert waited.stdout.strip() == test_case.expected_stdout
    assert test_case.expected_reason in waited.stdout + waited.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        WaitingVerifyTestCase(
            description="a group queued before the release opened merges during the wait",
            verify_description=_WAITING,
            queued_minutes=-5,
            expected_exit_code=0,
            expected_labelled=(),
        ),
        WaitingVerifyTestCase(
            description="a group queued after the release opened is held during the wait",
            verify_description=_WAITING,
            queued_minutes=5,
            expected_exit_code=1,
            expected_labelled=("1769",),
        ),
        WaitingVerifyTestCase(
            description="a building Verify is an attempt: even an early group is held",
            verify_description="Validating trusted release metadata and distributions",
            queued_minutes=-5,
            expected_exit_code=1,
            expected_labelled=("1769",),
        ),
        WaitingVerifyTestCase(
            description="the waiting words later in a description do not count",
            verify_description="Validating; Waiting for queued merges",
            queued_minutes=-5,
            expected_exit_code=1,
            expected_labelled=("1769",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_pending_verify_when_holding_then_only_a_group_the_waiting_checks_wait_for_goes_through(
    tmp_path: Path, test_case: WaitingVerifyTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    held: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            verify_description=test_case.verify_description,
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            merge_queue=((1769, test_case.queued_minutes),),
        ),
        run_id=500,
        arguments=("hold", history_sha(harness, "HEAD^"), history_sha(harness, "HEAD")),
    )
    assert held.returncode == test_case.expected_exit_code, held.stdout + held.stderr
    assert tuple(logged(harness, _LABELLED)) == test_case.expected_labelled


@pytest.mark.parametrize(
    "test_case",
    [
        WaitingRequeueTestCase(
            description="a pull request held during the wait stays held",
            held=(2305,),
            expected_requeued=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_waiting_release_when_requeueing_then_nothing_held_returns_until_it_ends(
    tmp_path: Path, test_case: WaitingRequeueTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    requeued: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify="pending",
            verify_description=_WAITING,
            release_please_runs=(),
            merge_queue=((2297, -5),),
            held=test_case.held,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("requeue",),
    )
    assert requeued.returncode == 0, requeued.stdout + requeued.stderr
    assert tuple(number for number, _ in logged(harness, _REQUEUED)) == test_case.expected_requeued


@pytest.mark.parametrize(
    "test_case",
    [
        ReleaseReplayTestCase(
            # 03:17 on 13 December: release 0.352.0 merged and the freeze requeued #2225, #2297,
            # #2299, #2300 and #2281 together. #2225 merged first and Release Please opened the
            # next release behind it; #2300 and #2281 then merged seconds apart, so #2300's run
            # checks after both left the queue.
            description="the 03:18 cycle: five groups merge under one release build",
            queued=((2297, -2), (2299, -2), (2300, -1), (2281, -1)),
            steps=(
                ("merge", 2297),
                ("checks", 0),
                ("merge", 2299),
                ("checks", 0),
                ("merge", 2300),
                ("merge", 2281),
                ("checks", 0),
                ("checks", 0),
                ("checks", 0),
            ),
            expected_merged=(2297, 2299, 2300, 2281),
            expected_decisions=("wait", "wait", "wait", "wait", "build"),
            expected_late_exit_code=1,
        ),
        ReleaseReplayTestCase(
            # 13 December: release 0.355.1 opened at 14:31 and its checks waited at 14:36 for the
            # groups queued before it. #2293 failed at 15:12, so the groups behind it rebuilt and
            # reached hold only at 16:03, after the 90-minute cap, where every one was held although
            # nothing had built; #2328, queued at 15:05, is a later arrival.
            description="the 16:03 cycle: a group queued before the release merges past the cap",
            queued=((2325, -87), (2316, -47), (2329, -22), (2326, -6), (2330, -2)),
            steps=(
                ("at", 5),
                ("checks", 0),
                ("at", 34),
                ("late", 2328),
                ("at", 92),
                ("merge", 2326),
                ("checks", 0),
                ("merge", 2325),
            ),
            expected_merged=(2326,),
            expected_decisions=("wait", "build"),
            expected_late_exit_code=1,
            expected_held=(2328, 2325),
        ),
        ReleaseReplayTestCase(
            description="past the cap, the first later group to reach hold starts the build",
            queued=((2325, -87), (2316, -47)),
            steps=(
                ("at", 5),
                ("checks", 0),
                ("at", 95),
                ("fail", 2325),
                ("late", 2328),
                ("checks", 0),
            ),
            expected_merged=(),
            expected_decisions=("wait", "start", "build"),
            expected_late_exit_code=1,
            expected_held=(2328,),
        ),
        ReleaseReplayTestCase(
            description="past the cap, groups that fail or keep rebuilding never stall the build",
            queued=((2325, -87), (2316, -47)),
            steps=(
                ("at", 5),
                ("checks", 0),
                ("at", 95),
                ("fail", 2325),
                ("restart", 0),
                ("checks", 0),
            ),
            expected_merged=(),
            expected_decisions=("wait", "start", "build"),
            expected_late_exit_code=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_release_cycle_when_replayed_then_groups_queued_before_it_merge_under_one_build(
    tmp_path: Path, test_case: ReleaseReplayTestCase
) -> None:
    replay: ReleaseReplay = ReleaseReplay(freeze_harness(tmp_path), test_case.queued)
    actions: dict[str, Callable[[int], None]] = {
        "at": replay.at,
        "merge": replay.merge,
        "fail": replay.fail,
        "late": replay.late,
        "restart": replay.restart,
        "checks": replay.checks,
    }
    for action, number in test_case.steps:
        actions[action](number)
    assert tuple(replay.merged) == test_case.expected_merged, replay.held
    assert tuple(replay.decisions) == test_case.expected_decisions
    assert tuple(replay.held) == test_case.expected_held
    assert replay.late_hold() == test_case.expected_late_exit_code


@pytest.mark.parametrize(
    "test_case",
    [
        RestartTestCase(
            description="the last group waited for failed: Release Please starts again",
            verify="pending",
            verify_description=_WAITING,
            merge_queue=((2310, 5),),
            opened_minutes_ago=30,
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_dispatches=1,
        ),
        RestartTestCase(
            description="the wait reached its cap with groups still queued: start the build",
            verify="pending",
            verify_description=_WAITING,
            merge_queue=((2297, -5),),
            opened_minutes_ago=95,
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_dispatches=1,
        ),
        RestartTestCase(
            description="a group waited for is still queued: its merge restarts the checks",
            verify="pending",
            verify_description=_WAITING,
            merge_queue=((2297, -5),),
            opened_minutes_ago=30,
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_dispatches=0,
        ),
        RestartTestCase(
            description="an unreadable queue starts nothing",
            verify="pending",
            verify_description=_WAITING,
            merge_queue=None,
            opened_minutes_ago=30,
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_dispatches=0,
        ),
        RestartTestCase(
            description="a Release Please run already working checks it again",
            verify="pending",
            verify_description=_WAITING,
            merge_queue=(),
            opened_minutes_ago=30,
            release_please_runs=((_RELEASE_PLEASE_RUN, "in_progress"),),
            expected_dispatches=0,
        ),
        RestartTestCase(
            description="checks that are building are left alone",
            verify="pending",
            verify_description="Validating trusted release metadata and distributions",
            merge_queue=(),
            opened_minutes_ago=30,
            release_please_runs=((_RELEASE_PLEASE_RUN, "completed"),),
            expected_dispatches=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_release_checks_left_waiting_when_the_schedule_runs_then_it_restarts_them_only_with_nothing_left(
    tmp_path: Path, test_case: RestartTestCase
) -> None:
    harness: FreezeHarness = freeze_harness(tmp_path)
    restarted: subprocess.CompletedProcess[str] = run_freeze(
        harness,
        state=freeze_state(
            verify=test_case.verify,
            verify_description=test_case.verify_description,
            release_please_runs=test_case.release_please_runs,
            merge_queue=test_case.merge_queue,
            opened_minutes_ago=test_case.opened_minutes_ago,
        ),
        run_id=_REQUEUEING_RUN,
        arguments=("restart",),
    )
    assert restarted.returncode == 0, restarted.stdout + restarted.stderr
    assert len(logged(harness, _DISPATCHED)) == test_case.expected_dispatches
