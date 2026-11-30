from pathlib import Path

import pytest

from scripts.release_pr_current.main.check import run_release_pr_current_check
from tests.unit.scripts.release_pr_current._helpers._test_types import ReleasePrCurrentTestCase
from tests.unit.scripts.release_pr_current._helpers.helpers import (
    HistoryCommit,
    build_history,
    release_commit,
    unlisted_shas,
)

_PREVIOUS_RELEASE: HistoryCommit = HistoryCommit(
    label="release_0_279",
    message="chore(main): release 0.279.0 (#1740)",
    files=((".release-please-manifest.json", '{".": "0.279.0"}'), ("CHANGELOG.md", "0.279.0\n")),
)
_OUTAGES: HistoryCommit = HistoryCommit(
    label="outages",
    message="feat(server): keep runs going through control server outages (#1742)",
    files=(("src/server.py", "outages\n"),),
)
_PRESERVE: HistoryCommit = HistoryCommit(
    label="preserve",
    message=(
        "feat!: keep own tables out of a schema named preserve (#1741)\n\n"
        "BREAKING CHANGE: own tables move to loader_schema."
    ),
    files=(("src/targets.py", "preserve\n"),),
)
_PAGED: HistoryCommit = HistoryCommit(
    label="paged",
    message="perf(server): read a run's statements a page at a time (#1737)",
    files=(("src/statements.py", "paged\n"),),
)
_DOCS: HistoryCommit = HistoryCommit(
    label="docs",
    message="docs: fix a link (#1744)",
    files=(("docs/links.md", "link\n"),),
)
_WEBSITE: HistoryCommit = HistoryCommit(
    label="website",
    message="feat(website): a new landing page (#1745)",
    files=(("website/index.md", "landing\n"),),
)


@pytest.mark.parametrize(
    "test_case",
    [
        ReleasePrCurrentTestCase(
            description="a release generated before a feat! and a perf landed on main",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _PRESERVE, _PAGED, release_commit("outages")),
            base="paged",
            expected_unlisted=("preserve", "paged"),
            expected_exit_code=1,
        ),
        ReleasePrCurrentTestCase(
            description="a group holding only a release that lists every releasable commit",
            commits=(
                _PREVIOUS_RELEASE,
                _OUTAGES,
                _PRESERVE,
                _PAGED,
                release_commit("outages", "preserve", "paged"),
            ),
            base="paged",
            expected_unlisted=(),
            expected_exit_code=0,
        ),
        ReleasePrCurrentTestCase(
            description="a pull request queued ahead of the release in the same group",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _PAGED, release_commit("outages")),
            base="outages",
            expected_unlisted=("paged",),
            expected_exit_code=1,
        ),
        ReleasePrCurrentTestCase(
            description="hidden types and excluded paths need no changelog entry",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _DOCS, _WEBSITE, release_commit("outages")),
            base="website",
            expected_unlisted=(),
            expected_exit_code=0,
        ),
        ReleasePrCurrentTestCase(
            description="a group without a release commit",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _PRESERVE),
            base="outages",
            expected_unlisted=(),
            expected_exit_code=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_merge_group_when_checking_the_release_then_unlisted_releasable_commits_fail(
    tmp_path: Path, test_case: ReleasePrCurrentTestCase
) -> None:
    shas: dict[str, str] = build_history(repo=tmp_path, commits=test_case.commits)
    head: str = shas[test_case.commits[-1].label]

    unlisted: list[str] = unlisted_shas(repo=tmp_path, base=shas[test_case.base], head=head)
    exit_code: int = run_release_pr_current_check(
        ["--repo", str(tmp_path), "--base", shas[test_case.base], "--head", head]
    )

    assert unlisted == sorted(shas[label] for label in test_case.expected_unlisted)
    assert exit_code == test_case.expected_exit_code
