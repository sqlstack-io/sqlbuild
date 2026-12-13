"""Run selectors read a past run from the local Recall history; audit: selects an audit by name."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from _pytest.capture import CaptureResult

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    InheritedRunSettingsTestCase,
    RecordedSettingsTestCase,
    RunSelectorPlanTestCase,
    RunSelectorRefusalTestCase,
    SettingSourcesTestCase,
    UnrecordedRunSettingsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    built_day,
    recalled_run_ids,
    recorded_build_settings,
    write_run_selector_project,
    write_run_settings_project,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RunSelectorPlanTestCase(
            description="failed: plans the failed models and the failed audit",
            selectors=("failed:{run}",),
            expected_models=["b", "c"],
            expected_audits=["a_matches_c"],
        ),
        RunSelectorPlanTestCase(
            description="failed:+ adds what reads the failed models, as rerunning from failure",
            selectors=("failed:{prefix}+",),
            expected_models=["b", "c", "d"],
            expected_audits=["a_matches_c"],
        ),
        RunSelectorPlanTestCase(
            description="run: less skipped: plans what the run selected but didn't skip",
            selectors=("run:{run}", "--exclude", "skipped:{run}"),
            expected_models=["a", "b", "c"],
            expected_audits=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_local_build_when_planning_with_run_selectors_then_its_results_are_selected(
    test_case: RunSelectorPlanTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_selector_project(tmp_path)
    main(["--project-dir", str(tmp_path), "--no-color", "build", "--no-tests"])
    capsys.readouterr()
    [run_id] = recalled_run_ids(tmp_path)
    selectors: list[str] = [
        selector.format(run=run_id, prefix=run_id[:8]) for selector in test_case.selectors
    ]

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "plan", "--json", *selectors]
    )
    captured: CaptureResult[str] = capsys.readouterr()

    assert exit_code == 0, captured.err
    plan: dict[str, Any] = json.loads(captured.out)
    assert (
        sorted(model["name"] for model in plan["models"]),
        plan["audits"],
    ) == (test_case.expected_models, test_case.expected_audits), captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        RunSelectorRefusalTestCase(
            description="a run ID shorter than 8 characters is refused",
            selectors=("failed:{short}",),
            expected_error="is too short: give the full ID or at least 8 characters of it",
        ),
        RunSelectorRefusalTestCase(
            description="audit: whose read the failed build never built is refused with S301",
            selectors=("audit:a_matches_c",),
            expected_error="audit 'a_matches_c' reads 'c', which is not selected",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_local_build_when_a_run_selector_is_too_short_then_the_plan_is_refused(
    test_case: RunSelectorRefusalTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_selector_project(tmp_path)
    main(["--project-dir", str(tmp_path), "--no-color", "build", "--no-tests"])
    capsys.readouterr()
    [run_id] = recalled_run_ids(tmp_path)
    selectors: list[str] = [selector.format(short=run_id[:7]) for selector in test_case.selectors]

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", "plan", *selectors])
    captured: CaptureResult[str] = capsys.readouterr()

    assert (exit_code != 0, test_case.expected_error in captured.err + captured.out) == (
        True,
        True,
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        InheritedRunSettingsTestCase(
            description="run: rebuilds with the run's --vars",
            arguments=("--select", "run:{run}"),
            expected_day=7,
        ),
        InheritedRunSettingsTestCase(
            description="a typed --vars key wins over the run's",
            arguments=("--select", "run:{run}", "--vars", '{"day": 30}'),
            expected_day=30,
        ),
        InheritedRunSettingsTestCase(
            description="--no-inherit takes the run's nodes with only the command's settings",
            arguments=("--select", "run:{run}", "--no-inherit"),
            expected_day=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_local_build_with_vars_when_rebuilding_from_its_run_then_it_starts_from_its_settings(
    test_case: InheritedRunSettingsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_settings_project(tmp_path)
    project: list[str] = ["--project-dir", str(tmp_path), "--no-color"]
    main([*project, "build", "--vars", '{"day": 7}', "--target", "dev"])
    [run_id] = recalled_run_ids(tmp_path)
    capsys.readouterr()

    exit_code: int = main(
        [
            *project,
            "build",
            *(argument.replace("{run}", run_id) for argument in test_case.arguments),
        ]
    )
    captured: CaptureResult[str] = capsys.readouterr()

    assert (
        exit_code,
        built_day(tmp_path),
        json.loads(recorded_build_settings(tmp_path)[0] or "null"),
    ) == (
        0,
        test_case.expected_day,
        {"vars": {"day": 7}},
    ), captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        UnrecordedRunSettingsTestCase(
            description="with recall.record_settings off, the rebuild says the run recorded none",
            recall_toml="\n[recall]\nrecord_settings = false\n",
            expected_error="has no recorded settings, so this command can't start from them",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_settings_recording_off_when_rebuilding_from_a_run_then_the_command_says_they_were_not_recorded(
    test_case: UnrecordedRunSettingsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_settings_project(tmp_path, recall_toml=test_case.recall_toml)
    project: list[str] = ["--project-dir", str(tmp_path), "--no-color"]
    main([*project, "build", "--vars", '{"day": 7}'])
    [run_id] = recalled_run_ids(tmp_path)
    capsys.readouterr()

    exit_code: int = main([*project, "build", "--select", f"failed:{run_id},run:{run_id}"])
    captured: CaptureResult[str] = capsys.readouterr()

    assert (
        exit_code,
        f"run {run_id} {test_case.expected_error}" in captured.err + captured.out,
        recorded_build_settings(tmp_path),
    ) == (1, True, [None]), captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        RecordedSettingsTestCase(
            description="a command without run settings records none, not that it recorded nothing",
            command=("compile",),
            expected_settings=["{}"],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_command_without_run_settings_when_recalled_then_it_records_an_empty_set(
    test_case: RecordedSettingsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_settings_project(tmp_path)

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.command])
    captured: CaptureResult[str] = capsys.readouterr()

    assert (exit_code, recorded_build_settings(tmp_path, test_case.command[0])) == (
        0,
        test_case.expected_settings,
    ), captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        SettingSourcesTestCase(
            description="a plan names the run for its own settings and the run's value a typed var replaced",
            first=("--vars", '{"day": 7, "note": "late run"}', "--full-refresh"),
            command=("plan", "--select", "run:{run}", "--vars", '{"day": 30}'),
            expected_lines=(
                "Settings for this plan",
                "  --full-refresh        from run {run}",
                "  --vars day=30         from command line (run {run} had 7)",
                "         note=late run  from run {run}",
            ),
        ),
        SettingSourcesTestCase(
            description="--no-inherit starts from nothing, so nothing is listed",
            first=(
                "--vars",
                '{"day": 7}',
            ),
            command=("plan", "--select", "run:{run}", "--no-inherit"),
            expected_lines=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_local_build_with_settings_when_a_command_starts_from_its_run_then_it_lists_where_each_setting_came_from(
    test_case: SettingSourcesTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_settings_project(tmp_path)
    project: list[str] = ["--project-dir", str(tmp_path), "--no-color"]
    main([*project, "build", *test_case.first])
    [run_id] = recalled_run_ids(tmp_path)
    capsys.readouterr()

    exit_code: int = main(
        [*project, *(word.replace("{run}", run_id) for word in test_case.command)]
    )
    captured: CaptureResult[str] = capsys.readouterr()

    expected: list[str] = [line.replace("{run}", run_id) for line in test_case.expected_lines]
    listed: list[str] = captured.err.splitlines()[: len(expected)]
    assert (exit_code, listed, "Settings for this" in captured.err) == (
        0,
        expected,
        bool(expected),
    ), captured.err
