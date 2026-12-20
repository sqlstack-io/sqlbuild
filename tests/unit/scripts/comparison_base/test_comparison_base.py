from pathlib import Path

import pytest

from scripts.line_caps._helpers import counting
from scripts.line_caps.main.check import run_line_caps_check
from tests.unit.scripts.comparison_base._test_types import (
    ComparisonBaseTestCase,
    DupesBaseTestCase,
    LineCapBaseTestCase,
)
from tests.unit.scripts.comparison_base.helpers import (
    checkout,
    comparison_base,
    dispatch_dupes_history,
    fake_fensu,
    new_duplicates,
    pull_request_history,
)


@pytest.mark.parametrize(
    "test_case",
    [
        LineCapBaseTestCase(
            description="measured against main under test, it is charged only its own lines",
            event="pull_request",
            argument="head",
            expected_status=0,
        ),
        LineCapBaseTestCase(
            # A merge group base is printed as given, so this measures against the pull
            # request's last sync, as pull_request.base.sha did.
            description="measured against its last sync, it is charged main's growth too",
            event="merge_group",
            argument="synced",
            expected_status=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_pull_request_behind_a_grown_main_when_checking_line_caps_then_base_decides(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: LineCapBaseTestCase
) -> None:
    monkeypatch.setattr(counting, "_FENSU", fake_fensu(tmp_path))
    repo: Path = tmp_path / "repo"
    commits: dict[str, str] = pull_request_history(repo)

    resolved, base = comparison_base(repo, test_case.event, commits[test_case.argument])
    status: int = run_line_caps_check(["--root", str(repo), "--base", base])

    assert (resolved, status) == (0, test_case.expected_status)


@pytest.mark.parametrize(
    "test_case",
    [
        ComparisonBaseTestCase(
            description="a pull request's test merge gives the main it merges into",
            event="pull_request",
            argument="head",
            checkout="merge",
            expected_status=0,
            expected_base="main",
        ),
        ComparisonBaseTestCase(
            description="a merge group keeps the base GitHub names",
            event="merge_group",
            argument="synced",
            checkout="merge",
            expected_status=0,
            expected_base="synced",
        ),
        ComparisonBaseTestCase(
            description="a dispatched branch head gives where it left main",
            event="workflow_dispatch",
            argument="main",
            checkout="head",
            expected_status=0,
            expected_base="synced",
        ),
        ComparisonBaseTestCase(
            description="a pull request whose checkout is not its test merge",
            event="pull_request",
            argument="head",
            checkout="head",
            expected_status=1,
            expected_base="",
        ),
        ComparisonBaseTestCase(
            description="a test merge of another pull request head",
            event="pull_request",
            argument="synced",
            checkout="merge",
            expected_status=1,
            expected_base="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_event_when_resolving_the_comparison_base_then_it_is_main_under_test(
    tmp_path: Path, test_case: ComparisonBaseTestCase
) -> None:
    repo: Path = tmp_path / "repo"
    commits: dict[str, str] = pull_request_history(repo)
    checkout(repo, commits[test_case.checkout])

    resolved: tuple[int, str] = comparison_base(repo, test_case.event, commits[test_case.argument])

    assert resolved == (test_case.expected_status, commits.get(test_case.expected_base, ""))


@pytest.mark.parametrize(
    "test_case",
    [
        DupesBaseTestCase(
            description="against where it left main, it is charged only its own code",
            base="dispatch",
            expected_status=0,
        ),
        DupesBaseTestCase(
            description="against main as it is now, it is charged main's removed duplicate",
            base="main",
            expected_status=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_dispatched_branch_behind_main_when_checking_new_duplicates_then_base_decides(
    tmp_path: Path, test_case: DupesBaseTestCase
) -> None:
    repo: Path = tmp_path / "repo"
    commits: dict[str, str] = dispatch_dupes_history(repo)
    resolved: tuple[int, str] = comparison_base(repo, "workflow_dispatch", commits["main"])
    base: str = {"dispatch": resolved[1], "main": commits["main"]}[test_case.base]

    status: int = new_duplicates(repo, base)

    assert (resolved, status) == ((0, commits["synced"]), test_case.expected_status)
