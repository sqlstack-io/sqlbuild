"""DuckDB E2E coverage: a cursor delete_insert writes only rows inside the window it replaces."""

import subprocess
from datetime import UTC, date, datetime
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    BatchWindowStep,
    BatchWindowTestCase,
    ReplayWindowTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    batch_window_values,
    delivery_window_ids,
    prepare_batch_window_project,
    prepare_delivery_window_project,
    write_batch_window_events,
    write_delivery_window_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_BUILD: tuple[str, ...] = ("--no-color", "build")
_FULL_REFRESH: tuple[str, ...] = ("--no-color", "build", "--full-refresh")


@pytest.mark.parametrize(
    "test_case",
    [
        BatchWindowTestCase(
            description="rows moved past every batch are refused on each build and never kept",
            output_ts="ts + INTERVAL 10 DAY",
            steps=(
                BatchWindowStep("build over 5 rows", 5, _BUILD, 1, None),
                BatchWindowStep("build over 5 rows", 5, _BUILD, 1, None),
                BatchWindowStep("full refresh over 5 rows", 5, _FULL_REFRESH, 1, None),
            ),
        ),
        BatchWindowTestCase(
            description="a later batch's moved rows are refused and the earlier rows stay once",
            output_ts="CASE WHEN value >= 4 THEN ts + INTERVAL 10 DAY ELSE ts END",
            steps=(
                BatchWindowStep("build over 3 rows", 3, _BUILD, 0, (1, 2, 3)),
                BatchWindowStep("build over 5 rows", 5, _BUILD, 1, (1, 2, 3)),
                BatchWindowStep("full refresh over 5 rows", 5, _FULL_REFRESH, 1, (1, 2, 3)),
            ),
        ),
        BatchWindowTestCase(
            description="a row exactly at its batch's end is refused",
            output_ts="ts + INTERVAL 12 HOUR",
            steps=(BatchWindowStep("build over 5 rows", 5, _BUILD, 1, None),),
        ),
        BatchWindowTestCase(
            description="a row without a cursor value is refused",
            output_ts="CASE WHEN value = 1 THEN NULL ELSE ts END",
            steps=(BatchWindowStep("build over 5 rows", 5, _BUILD, 1, None),),
        ),
        BatchWindowTestCase(
            description="a cursor passed through unchanged builds every row once",
            output_ts="ts",
            steps=(
                BatchWindowStep("build over 5 rows", 5, _BUILD, 0, (1, 2, 3, 4, 5)),
                BatchWindowStep("build over 5 rows", 5, _BUILD, 0, (1, 2, 3, 4, 5)),
                BatchWindowStep("full refresh over 5 rows", 5, _FULL_REFRESH, 0, (1, 2, 3, 4, 5)),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rows_outside_their_batch_window_when_building_then_the_batch_is_refused(
    test_case: BatchWindowTestCase, tmp_path: Path
) -> None:
    today: date = datetime.now(UTC).date()
    project_dir: Path = prepare_batch_window_project(
        tmp_path=tmp_path, today=today, output_ts=test_case.output_ts
    )

    step: BatchWindowStep
    for step in test_case.steps:
        write_batch_window_events(project_dir=project_dir, today=today, events=step.events)
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=step.command, project_dir=project_dir
        )
        output: str = result.stdout + result.stderr

        assert result.returncode == step.expected_exit_code, output
        assert (test_case.expected_refusal in output) == (step.expected_exit_code == 1), (
            step.description
        )
        assert "[B006]" not in output, output
        assert batch_window_values(project_dir=project_dir) == step.expected_values, output


@pytest.mark.parametrize(
    "test_case",
    [
        ReplayWindowTestCase(
            description="a delivery written after its window refuses the replay and keeps the rows",
            steps=(
                BatchWindowStep("build over 2 deliveries", 2, _BUILD, 0, (1, 2)),
                BatchWindowStep("build over 4 deliveries", 4, _BUILD, 1, (1, 2)),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 1, (1, 2)),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_rows_outside_the_replay_window_when_building_then_the_replay_is_refused(
    test_case: ReplayWindowTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_delivery_window_project(tmp_path=tmp_path)

    step: BatchWindowStep
    for step in test_case.steps:
        write_delivery_window_rows(project_dir=project_dir, deliveries=step.events)
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=step.command, project_dir=project_dir
        )
        output: str = result.stdout + result.stderr

        assert result.returncode == step.expected_exit_code, output
        assert (test_case.expected_refusal in output) == (step.expected_exit_code == 1), (
            step.description
        )
        assert delivery_window_ids(project_dir=project_dir) == step.expected_values, output
