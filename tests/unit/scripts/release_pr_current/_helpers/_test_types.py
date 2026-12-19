from dataclasses import dataclass

from tests.unit.scripts.release_pr_current._helpers.helpers import HistoryCommit


@dataclass(frozen=True)
class ReleasePrCurrentTestCase:
    """Main's history, where the merge group starts, and the commits its release must list."""

    description: str
    commits: tuple[HistoryCommit, ...]
    base: str
    expected_unlisted: tuple[str, ...]
    expected_exit_code: int


@dataclass(frozen=True)
class LandingCommitsTestCase:
    """Main's history, the commit a release was built on, and the commits that would change it."""

    description: str
    commits: tuple[HistoryCommit, ...]
    base: str
    expected_landing: tuple[str, ...]


@dataclass(frozen=True)
class RequeueTestCase:
    """Held pull requests, the release attempt's state, and which of them requeue sends back."""

    description: str
    verify: str
    release_please_runs: tuple[tuple[int, str], ...]
    queued: tuple[tuple[int, int], ...]
    drafts: tuple[int, ...]
    expected_requeued: tuple[str, ...]
    expected_unlabelled: tuple[str, ...]


@dataclass(frozen=True)
class RefreshedReleaseTestCase:
    """A release head Release Please just refreshed, with no Verify yet, the Release Please runs
    working, and what hold and requeue do with a releasable group then."""

    description: str
    release_please_runs: tuple[tuple[int, str], ...]
    expected_hold_exit_code: int
    expected_labelled: tuple[str, ...]
    expected_requeued: tuple[str, ...]


@dataclass(frozen=True)
class HiddenWheelChangeTestCase:
    """A merge group of one commit Release Please leaves out of the changelog, under a release, and
    whether hold keeps it out of the queue."""

    description: str
    message: str
    # The path the commit changes.
    path: str
    expected_exit_code: int
    expected_labelled: tuple[str, ...]


@dataclass(frozen=True)
class DraftReleaseHoldTestCase:
    """A releasable merge group under a ready or draft release pull request, and whether hold
    keeps it out of the queue."""

    description: str
    release_draft: bool
    expected_exit_code: int
    expected_labelled: tuple[str, ...]


@dataclass(frozen=True)
class QueuedBeforeReleaseTestCase:
    """Groups queued at each of `queued_minutes` after the release pull request opened, held or
    let through under each of its refreshes, whose Verify started `refreshes` minutes ago."""

    description: str
    queued_minutes: tuple[int, ...]
    refreshes: tuple[int, ...]
    expected_let_through: int
    expected_held: int


@dataclass(frozen=True)
class FreezeSequenceTestCase:
    """A group held under a release attempt, its runs, and what hold and requeue do to them."""

    description: str
    group_runs: tuple[tuple[int, str, str, str], ...]
    caller_run: int
    expected_cancelled: tuple[str, ...]
    expected_requeued: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class VerifyConcurrencyTestCase:
    """Two Verify runs' events, and whether the second waits for or cancels the first."""

    description: str
    first: dict[str, object]
    second: dict[str, object]
    expected_same_group: bool
    expected_cancel_in_progress: bool


@dataclass(frozen=True)
class DequeueTestCase:
    """A queued or unqueued release pull request built on a main commit, the head GitHub reports
    for it (its branch, or a commit the checkout can't read), a push that lands only a ci commit,
    and whether Release Please's run takes it out of the merge queue."""

    description: str
    release_queued: bool
    built_on: str
    release_head: str
    expected_dequeued: bool


@dataclass(frozen=True)
class PendingAttemptTestCase:
    """A pending Verify, the Release Please runs created before and after it started, and whether
    hold keeps a releasable group out of the queue."""

    description: str
    release_please_runs: tuple[tuple[int, str], ...]
    later_release_please_runs: tuple[tuple[int, str], ...]
    expected_exit_code: int
    expected_labelled: tuple[str, ...]


@dataclass(frozen=True)
class WatchRunTestCase:
    """How many times gh run watch fails, what each gh run view reads, and whether
    watch_workflow_run.sh reports the run as passed after how many watches."""

    description: str
    watch_failures: int
    views: tuple[str, ...]
    expected_exit_code: int
    expected_watches: int


@dataclass(frozen=True)
class AheadOfReleaseTestCase:
    """The pull requests queued ahead of the release pull request in its merge group, the
    group's base as GitHub gives it, an index into main and then the commits before the release (0
    for main, -1 for the release's parent), the merge queue as "(number, calls answered queued)",
    where one still queued answers twice, and which of them its hold labels and takes out of the
    queue."""

    description: str
    ahead: tuple[str, ...]
    base: int
    queued: tuple[tuple[int, int], ...]
    expected_held: tuple[str, ...]


@dataclass(frozen=True)
class HeldGroupTestCase:
    """A pull request queued ahead of a held group's own, and which of them hold labels and which
    it takes out of the queue."""

    description: str
    ahead: str
    expected_labelled: tuple[str, ...]
    expected_left_queue: tuple[str, ...]


@dataclass(frozen=True)
class GroupQueueTimeTestCase:
    """A group of two pull requests, each queued so many minutes after the release pull request
    opened, and the pull requests hold labels."""

    description: str
    enqueued: tuple[tuple[int, int], ...]
    expected_labelled: tuple[str, ...]


@dataclass(frozen=True)
class RequeueOrderTestCase:
    """Pull requests held for a release, and the order requeue returns them in."""

    description: str
    held: tuple[int, ...]
    expected_requeued: tuple[str, ...]


@dataclass(frozen=True)
class QueueWaitTestCase:
    """The merge queue's entries, each queued that many minutes after the release pull request
    opened, how long ago it opened, other Release Please runs, each on main at a commit labelled
    "feat", "docs", or "" for none, and whether its checks wait for them or build now."""

    description: str
    merge_queue: tuple[tuple[int, int], ...] | None
    opened_minutes_ago: int
    release_please_runs: tuple[tuple[int, str, str], ...]
    expected_exit_code: int
    expected_stdout: str
    expected_reason: str


@dataclass(frozen=True)
class WaitingVerifyTestCase:
    """A release head's pending Verify, its description, when the held group's pull request #1769
    was queued, and whether hold keeps it out of the queue under it."""

    description: str
    verify_description: str
    queued_minutes: int
    expected_exit_code: int
    expected_labelled: tuple[str, ...]


@dataclass(frozen=True)
class RestartTestCase:
    """A release head's Verify, the merge queue and Release Please's runs, and whether restart
    starts Release Please to check the release again."""

    description: str
    verify: str
    verify_description: str
    merge_queue: tuple[tuple[int, int], ...] | None
    opened_minutes_ago: int
    release_please_runs: tuple[tuple[int, str], ...]
    expected_dispatches: int


@dataclass(frozen=True)
class WaitingRequeueTestCase:
    """Pull requests held under a release whose checks wait for queued merges, and which of them
    requeue sends back."""

    description: str
    held: tuple[int, ...]
    expected_requeued: tuple[str, ...]


@dataclass(frozen=True)
class ReleaseReplayTestCase:
    """Groups queued that many minutes before a release opened, the clock, merges, failures, later
    arrivals, restarts and release checks in the order they happen, and what merged, what each
    check decided or which run a restart or hold started, what was held, and whether a later group
    is held once the release builds."""

    description: str
    queued: tuple[tuple[int, int], ...]
    steps: tuple[tuple[str, int], ...]
    expected_merged: tuple[int, ...]
    expected_decisions: tuple[str, ...]
    expected_late_exit_code: int
    expected_held: tuple[int, ...] = ()
