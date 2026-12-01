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
