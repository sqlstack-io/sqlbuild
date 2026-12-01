from pathlib import Path

import pytest

from scripts.release_pr_current.main.check import run_release_pr_current_check
from scripts.release_pr_current.main.landing import run_landing_commits
from tests.unit.scripts.release_pr_current._helpers._test_types import (
    LandingCommitsTestCase,
    ReleasePrCurrentTestCase,
)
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

_MANIFEST_SYNC: HistoryCommit = HistoryCommit(
    label="manifest_sync",
    message="chore: sync the release manifest after a revert (#1746)",
    files=((".release-please-manifest.json", '{".": "0.279.1"}'),),
)
_EMPTY: HistoryCommit = HistoryCommit(
    label="empty", message="perf: an empty squash (#1747)", files=()
)
_RELEASE_AS: HistoryCommit = HistoryCommit(
    label="release_as",
    message="docs: pin the next version (#1748)\n\nRelease-As: 0.280.0",
    files=(("docs/version.md", "0.280.0\n"),),
)
_RELEASE_AS_NEXT: HistoryCommit = HistoryCommit(
    label="release_as_next",
    message="docs: no version to pin yet (#1750)\n\nRelease-As: next",
    files=(("docs/next.md", "next\n"),),
)
_MENTIONS_BREAKING: HistoryCommit = HistoryCommit(
    label="mentions_breaking",
    message="docs: explain when a BREAKING CHANGE: footer applies (#1749)",
    files=(("docs/footers.md", "footers\n"),),
)

_CI: HistoryCommit = HistoryCommit(
    label="ci",
    message="ci: cache the dependency build (#1751)",
    files=((".github/workflows/verify.yml", "cache\n"),),
)
_BREAKING_DOCS: HistoryCommit = HistoryCommit(
    label="breaking_docs",
    message="docs!: rename the guide's anchors (#1752)",
    files=(("docs/anchors.md", "anchors\n"),),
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
            description="a manifest edit without a changelog is not a release",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _MANIFEST_SYNC, release_commit("outages")),
            base="outages",
            expected_unlisted=(),
            expected_exit_code=0,
        ),
        ReleasePrCurrentTestCase(
            description="an empty releasable squash needs an entry, a breaking mention does not",
            commits=(
                _PREVIOUS_RELEASE,
                _OUTAGES,
                _EMPTY,
                _MENTIONS_BREAKING,
                _RELEASE_AS_NEXT,
                release_commit("outages"),
            ),
            base="outages",
            expected_unlisted=("empty",),
            expected_exit_code=1,
        ),
        ReleasePrCurrentTestCase(
            description="a hidden type with a Release-As footer needs an entry",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _RELEASE_AS, release_commit("outages")),
            base="release_as",
            expected_unlisted=("release_as",),
            expected_exit_code=1,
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


@pytest.mark.parametrize(
    "test_case",
    [
        LandingCommitsTestCase(
            description="ci and docs commits after the build leave the release unchanged",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _CI, _DOCS, _WEBSITE),
            base="outages",
            expected_landing=(),
        ),
        LandingCommitsTestCase(
            description="a feat! and a perf after the build change the release",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _CI, _PRESERVE, _PAGED),
            base="outages",
            expected_landing=("preserve", "paged"),
        ),
        LandingCommitsTestCase(
            description="a breaking hidden type and a Release-As footer change the release",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, _BREAKING_DOCS, _MENTIONS_BREAKING, _RELEASE_AS),
            base="outages",
            expected_landing=("breaking_docs", "release_as"),
        ),
        LandingCommitsTestCase(
            description="a group holding the release, with a perf queued after it",
            commits=(_PREVIOUS_RELEASE, _OUTAGES, release_commit("outages"), _PAGED),
            base="outages",
            expected_landing=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_commits_after_a_release_build_when_listing_them_then_only_releasable_ones_land(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: LandingCommitsTestCase
) -> None:
    shas: dict[str, str] = build_history(repo=tmp_path, commits=test_case.commits)
    head: str = shas[test_case.commits[-1].label]

    exit_code: int = run_landing_commits(
        ["--repo", str(tmp_path), "--base", shas[test_case.base], "--head", head]
    )

    assert exit_code == 0
    assert [line.split()[0] for line in capsys.readouterr().out.splitlines()] == [
        shas[label][:10] for label in test_case.expected_landing
    ]
