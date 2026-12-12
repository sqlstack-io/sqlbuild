import subprocess
from pathlib import Path

import pytest

from tests.unit.scripts.release_pr_current._helpers._test_types import (
    DequeueTestCase,
    FrontTestCase,
    VerifyConcurrencyTestCase,
    WatchRunTestCase,
)
from tests.unit.scripts.release_pr_current._helpers.helpers import (
    QueueHarness,
    commit_on,
    history_sha,
    logged,
    queue_harness,
    queue_state,
    run_queue,
    verify_concurrency,
)

_DEQUEUED: str = "dequeuePullRequest(input: {id: $id})"
_ENQUEUED_AT_FRONT: str = (
    "enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head, jump: true})"
)
_MUTATION: str = r"((?:de|en)queuePullRequest\(input: \{[^}]*\}\))"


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
    harness: QueueHarness = queue_harness(tmp_path)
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
    dequeued: subprocess.CompletedProcess[str] = run_queue(
        harness,
        state=queue_state(
            release_queued=test_case.release_queued, release_head=test_case.release_head
        ),
        arguments=("dequeue", head),
    )
    assert dequeued.returncode == 0, dequeued.stdout + dequeued.stderr
    assert logged(harness, _MUTATION).count(_DEQUEUED) == int(test_case.expected_dequeued)


@pytest.mark.parametrize(
    "test_case",
    [
        FrontTestCase(
            description="not in the merge queue",
            release_position=0,
            expected_mutations=(_ENQUEUED_AT_FRONT,),
        ),
        FrontTestCase(
            description="queued at position 3",
            release_position=3,
            expected_mutations=(_DEQUEUED, _ENQUEUED_AT_FRONT),
        ),
        FrontTestCase(
            description="queued further back by the delivery app after a refused jump",
            release_position=3,
            release_enqueuer="delivery[bot]",
            expected_mutations=(),
        ),
        FrontTestCase(
            description="already at the front",
            release_position=1,
            expected_mutations=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_release_pull_request_when_putting_it_at_the_front_then_it_jumps_the_queue_unless_already_there(
    tmp_path: Path, test_case: FrontTestCase
) -> None:
    harness: QueueHarness = queue_harness(tmp_path)
    fronted: subprocess.CompletedProcess[str] = run_queue(
        harness,
        state=queue_state(
            release_position=test_case.release_position,
            release_enqueuer=test_case.release_enqueuer,
        ),
        arguments=("front", "1775"),
    )
    assert fronted.returncode == 0, fronted.stdout + fronted.stderr
    assert tuple(logged(harness, _MUTATION)) == test_case.expected_mutations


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
    harness: QueueHarness = queue_harness(tmp_path)
    state: dict[str, object] = {"watch_failures": test_case.watch_failures}
    state["views"] = list(test_case.views)
    watched: subprocess.CompletedProcess[str] = run_queue(
        harness, state=state, arguments=("900",), script="watch_workflow_run.sh"
    )
    assert watched.returncode == test_case.expected_exit_code, watched.stdout + watched.stderr
    assert len(logged(harness, r"^run watch 900 ")) == test_case.expected_watches


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
