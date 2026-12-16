"""Run selectors read a past run from the local Recall history; audit: selects an audit by name."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from _pytest.capture import CaptureResult

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    AuditSelectorRefusalTestCase,
    InheritedRunSettingsTestCase,
    InheritedWindowRebuildTestCase,
    PastRunCommandTestCase,
    RecordedSettingsTestCase,
    RunSelectorPlanTestCase,
    RunSelectorRefusalTestCase,
    UnrecordedRunSettingsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    FAIL_FAST_SELECTOR_PROJECT_FILES,
    backfill_totals,
    built_day,
    recalled_run_ids,
    recorded_build_settings,
    write_run_selector_project,
    write_run_settings_project,
    write_windowed_totals_project,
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
        RunSelectorPlanTestCase(
            description="failed: plans a fail-fast build's failure and the node it never reached",
            selectors=("failed:{run}",),
            expected_models=["aaa_broken", "zzz_healthy"],
            expected_audits=[],
        ),
        RunSelectorPlanTestCase(
            description="skipped: holds back the reader of the failure, not the node never reached",
            selectors=("+skipped:{run}",),
            expected_models=["aaa_broken", "mmm_reads_broken"],
            expected_audits=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_fail_fast_local_build_when_planning_with_run_selectors_then_unreached_nodes_are_failed(
    test_case: RunSelectorPlanTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_selector_project(tmp_path, files=FAIL_FAST_SELECTOR_PROJECT_FILES)
    main(
        [
            "--project-dir",
            str(tmp_path),
            "--no-color",
            "build",
            "--no-tests",
            "--fail-fast",
            "--concurrency",
            "1",
        ]
    )
    capsys.readouterr()
    [run_id] = recalled_run_ids(tmp_path)
    selectors: list[str] = [selector.format(run=run_id) for selector in test_case.selectors]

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
        PastRunCommandTestCase(
            description="freshness of a run's nodes starts from the run's variables",
            arguments=("freshness", "--select", "run:{run}"),
            expected_settings={"vars": {"day": 7}},
        ),
        PastRunCommandTestCase(
            description="a clone of a run's nodes starts from the run's variables",
            arguments=("clone", "--select", "run:{run}", "--from", "prod"),
            expected_settings={"from_target": "prod", "vars": {"day": 7}},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_local_build_when_freshness_or_a_clone_selects_its_run_then_it_starts_from_its_settings(
    test_case: PastRunCommandTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_settings_project(
        tmp_path,
        recall_toml=(
            '\n[targets.prod]\nschema = "prod"\n\n[targets.prod.clone]\n'
            "allow_as_clone_origin = true\n\n[targets.dev.clone]\nallow_as_clone_destination = true\n"
        ),
    )
    project: list[str] = ["--project-dir", str(tmp_path), "--no-color"]
    main([*project, "build", "--vars", '{"day": 7}', "--target", "prod"])
    [run_id] = recalled_run_ids(tmp_path)
    capsys.readouterr()

    exit_code: int = main(
        [*project, *(argument.replace("{run}", run_id) for argument in test_case.arguments)]
    )
    captured: CaptureResult[str] = capsys.readouterr()

    assert (
        exit_code,
        json.loads(recorded_build_settings(tmp_path, test_case.arguments[0])[0] or "null"),
    ) == (0, test_case.expected_settings), captured.out + captured.err


AUDIT_REFUSAL: str = (
    "error[S010]: selector 'audit:a_matches_c' selects an audit; "
    "only plan, check, build, test, audit, seed and load select audits"
)


@pytest.mark.parametrize(
    "test_case",
    [
        AuditSelectorRefusalTestCase(
            description="freshness refuses audit: rather than checking no sources",
            arguments=("freshness", "--select", "audit:a_matches_c"),
            expected_error=AUDIT_REFUSAL,
        ),
        AuditSelectorRefusalTestCase(
            description="a clone refuses audit: rather than copying nothing",
            arguments=("clone", "--select", "audit:a_matches_c", "--from", "prod"),
            expected_error=AUDIT_REFUSAL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_selector_when_freshness_or_a_clone_resolves_it_then_it_is_refused(
    test_case: AuditSelectorRefusalTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_run_selector_project(tmp_path)
    with (tmp_path / "sqlbuild_project.toml").open("a", encoding="utf-8") as config:
        _ = config.write(
            '\n[targets.prod]\nschema = "prod"\n\n[targets.prod.clone]\n'
            "allow_as_clone_origin = true\n\n[targets.dev.clone]\n"
            "allow_as_clone_destination = true\n"
        )

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.arguments])
    captured: CaptureResult[str] = capsys.readouterr()

    assert (exit_code != 0, test_case.expected_error in captured.err + captured.out) == (
        True,
        True,
    ), captured.out + captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        InheritedWindowRebuildTestCase(
            description="failed: rebuilds a backfill's failed model without a cursor in its window",
            window=("--start-cursor-int", "3", "--end-cursor-int", "6"),
            expected_flag=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_backfill_whose_model_without_cursor_failed_when_rebuilding_its_failures_then_it_runs(
    test_case: InheritedWindowRebuildTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_windowed_totals_project(tmp_path, flag="x")
    project: list[str] = ["--project-dir", str(tmp_path), "--no-color"]
    backfill: int = main([*project, "build", *test_case.window])
    [run_id] = recalled_run_ids(tmp_path)
    write_windowed_totals_project(tmp_path, flag=str(test_case.expected_flag))
    capsys.readouterr()

    exit_code: int = main([*project, "build", "--select", f"failed:{run_id}"])
    captured: CaptureResult[str] = capsys.readouterr()

    orders_total, totals = backfill_totals(tmp_path)
    assert (backfill, exit_code, totals) == (
        1,
        0,
        [(orders_total, test_case.expected_flag)],
    ), captured.out + captured.err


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
