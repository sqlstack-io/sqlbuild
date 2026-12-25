"""DuckDB E2E coverage: cursor incrementals write only rows their window allows."""

import subprocess
from datetime import UTC, date, datetime
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    BatchWindowStep,
    BatchWindowTestCase,
    FirstBuildWindowTestCase,
    PartialRebuildStep,
    PartialRebuildTestCase,
    ReplayWindowTestCase,
    TimeZoneBatchWindowTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    batch_window_values,
    delivery_window_ids,
    prepare_batch_window_project,
    prepare_delivery_window_project,
    write_batch_window_edge_events,
    write_batch_window_events,
    write_batch_window_model,
    write_delivery_window_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_BUILD: tuple[str, ...] = ("--no-color", "build")
_FULL_REFRESH: tuple[str, ...] = ("--no-color", "build", "--full-refresh")
_TARGET_DROPPED: str = (
    "This build had already replaced main.delivery_events, so it was dropped and the next run "
    "builds it from the start"
)
_WINDOWED_FULL_REFRESH: tuple[str, ...] = (
    *_FULL_REFRESH,
    "--start-cursor",
    "2026-02-25",
    "--end-cursor",
    "2026-02-27",
)
_NOTHING_WRITTEN: str = "No rows from this build were written"
_FAILS_ON_FOURTH_DAY: str = (
    "CAST(CASE WHEN value = 4 THEN 'x' ELSE CAST(value AS VARCHAR) END AS INTEGER)"
)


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
        TimeZoneBatchWindowTestCase(description="built in UTC", time_zone="UTC"),
        TimeZoneBatchWindowTestCase(
            description="built in New York time", time_zone="America/New_York"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_timestamptz_rows_on_batch_edges_when_building_in_any_time_zone_then_each_row_is_kept_once(
    test_case: TimeZoneBatchWindowTestCase, tmp_path: Path
) -> None:
    today: date = datetime.now(UTC).date()
    project_dir: Path = prepare_batch_window_project(
        tmp_path=tmp_path, today=today, output_ts="ts", ts_type="TIMESTAMPTZ"
    )
    write_batch_window_edge_events(project_dir=project_dir, today=today)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=_BUILD, project_dir=project_dir, env={"TZ": test_case.time_zone}
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == 0, output
    assert batch_window_values(project_dir=project_dir) == test_case.expected_values, output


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


@pytest.mark.parametrize(
    "test_case",
    [
        FirstBuildWindowTestCase(
            description="an append first build with a delivery past its window is refused",
            strategy="append",
            cursor="delivered_on",
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 1, None),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 1, None),
            ),
        ),
        FirstBuildWindowTestCase(
            description="a delete_insert first build with a delivery past its window is refused",
            strategy="delete_insert",
            cursor="delivered_on",
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 1, None),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 1, None),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an append cursor passed through unchanged keeps every delivery",
            strategy="append",
            cursor="ordered_on",
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 0, (1, 2, 3)),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 0, (1, 2, 3, 3, 4, 5)),
            ),
        ),
        FirstBuildWindowTestCase(
            description="a delete_insert cursor passed through unchanged keeps every delivery",
            strategy="delete_insert",
            cursor="ordered_on",
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 0, (1, 2, 3)),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 0, (1, 2, 3, 4, 5)),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an immediate append first build is refused and leaves no table",
            strategy="append",
            cursor="delivered_on",
            promotion_mode="immediate",
            expected_refusal=("[R012]", _TARGET_DROPPED),
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 1, None),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 1, None),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an immediate delete_insert first build is refused and leaves no table",
            strategy="delete_insert",
            cursor="delivered_on",
            promotion_mode="immediate",
            expected_refusal=("[R012]", _TARGET_DROPPED),
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 1, None),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 1, None),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an immediate append full refresh is refused and keeps the live rows",
            strategy="append",
            cursor="delivered_on",
            promotion_mode="immediate",
            expected_refusal=("[R012]", _NOTHING_WRITTEN),
            steps=(
                BatchWindowStep("build over 2 deliveries", 2, _BUILD, 0, (1, 2)),
                BatchWindowStep(
                    "full refresh over 3 deliveries", 3, _WINDOWED_FULL_REFRESH, 1, (1, 2)
                ),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an immediate delete_insert full refresh is refused and keeps the live rows",
            strategy="delete_insert",
            cursor="delivered_on",
            promotion_mode="immediate",
            expected_refusal=("[R012]", _NOTHING_WRITTEN),
            steps=(
                BatchWindowStep("build over 2 deliveries", 2, _BUILD, 0, (1, 2)),
                BatchWindowStep(
                    "full refresh over 3 deliveries", 3, _WINDOWED_FULL_REFRESH, 1, (1, 2)
                ),
            ),
        ),
        FirstBuildWindowTestCase(
            description="an immediate append cursor passed through unchanged keeps every delivery",
            strategy="append",
            cursor="ordered_on",
            promotion_mode="immediate",
            steps=(
                BatchWindowStep("build over 3 deliveries", 3, _BUILD, 0, (1, 2, 3)),
                BatchWindowStep("build over 5 deliveries", 5, _BUILD, 0, (1, 2, 3, 3, 4, 5)),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_first_build_with_rows_past_its_window_when_building_then_it_is_refused(
    test_case: FirstBuildWindowTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_delivery_window_project(
        tmp_path=tmp_path,
        strategy=test_case.strategy,
        cursor=test_case.cursor,
        promotion_mode=test_case.promotion_mode,
    )

    step: BatchWindowStep
    for step in test_case.steps:
        write_delivery_window_rows(project_dir=project_dir, deliveries=step.events)
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=step.command, project_dir=project_dir
        )
        output: str = result.stdout + result.stderr

        assert delivery_window_ids(project_dir=project_dir) == step.expected_values, output
        assert result.returncode == step.expected_exit_code, output
        assert all(fragment in output for fragment in test_case.expected_refusal) == (
            step.expected_exit_code == 1
        ), (step.description, output)


@pytest.mark.parametrize(
    "test_case",
    [
        PartialRebuildTestCase(
            description="a first build that failed partway is rebuilt, never published",
            steps=(
                PartialRebuildStep(
                    "the fourth batch fails the first build", _FAILS_ON_FOURTH_DAY, 1, None
                ),
                PartialRebuildStep(
                    "the next build fails again and publishes nothing",
                    _FAILS_ON_FOURTH_DAY,
                    1,
                    None,
                ),
                PartialRebuildStep(
                    "once fixed, every batch is built once", "value", 0, (1, 2, 3, 4, 5)
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_first_build_failed_at_a_later_batch_when_building_again_then_no_partial_table_is_published(
    test_case: PartialRebuildTestCase, tmp_path: Path
) -> None:
    today: date = datetime.now(UTC).date()
    project_dir: Path = prepare_batch_window_project(tmp_path=tmp_path, today=today, output_ts="ts")
    write_batch_window_events(project_dir=project_dir, today=today, events=5)

    step: PartialRebuildStep
    for step in test_case.steps:
        write_batch_window_model(
            project_dir=project_dir, today=today, output_value=step.output_value
        )
        result: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
        output: str = result.stdout + result.stderr

        assert result.returncode == step.expected_exit_code, output
        assert (test_case.expected_failure in output) == (step.expected_exit_code == 1), (
            step.description
        )
        assert batch_window_values(project_dir=project_dir) == step.expected_values, output
