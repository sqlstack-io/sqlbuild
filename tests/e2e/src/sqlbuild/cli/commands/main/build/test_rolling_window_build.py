"""DuckDB E2E coverage: a rolling-window microbatch model loads the current period and first-builds from cursor_start."""

import subprocess
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    PinnedClockBuild,
    PinnedClockRollingWindowTestCase,
    RollingWindowBuildTestCase,
    RollingWindowPlanFailureTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    PINNED_CLOCK_ENV,
    pinned_clock_seed,
    rolling_window_project_files,
    rolling_window_rows,
    rolling_window_seed,
    write_pinned_clock_plugin,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
)

_MODEL: str = dedent(
    """
    MODEL (
      description "Daily events in a rolling window",
      materialized incremental,
      incremental_strategy delete_insert,
      incremental_mode microbatch,
      microbatch_strategy rolling_window,
      cursor event_date,
      cursor_type timestamp,
      cursor_grain day,
      lookback {lookback},
      batch_size 1d,{cursor_start}
      cursor_inputs (
        events event_date,
      ),
      columns (
        event_date (type DATE),
        value (type INTEGER),
      ),
    );

    SELECT
      CAST(event_date AS DATE) AS event_date,
      CAST(value AS INTEGER) AS value
    FROM __seed("events")
    WHERE event_date >= __cursor_start() AND event_date < __cursor_end()
    """
).strip()

_COMPLETE_PERIODS: str = "\n      allow_partial_period false,"
_BUILD: tuple[str, ...] = ("--no-color", "build")
_FULL_REFRESH: tuple[str, ...] = ("--no-color", "build", "--full-refresh")


@pytest.mark.parametrize(
    "test_case",
    [
        RollingWindowBuildTestCase(
            description="a first build starts at cursor_start, and each run replaces the lookback and today",
            lookback="2d",
            cursor_start_line='\n      cursor_start "{start}",',
            cursor_start_days_ago=5,
            expected_first_build={5: 1, 4: 1, 3: 1, 2: 1, 1: 1, 0: 1},
            expected_second_build={5: 1, 4: 1, 3: 1, 2: 2, 1: 2, 0: 2},
        ),
        RollingWindowBuildTestCase(
            description="without cursor_start a first build covers the lookback and today",
            lookback="2d",
            cursor_start_line="",
            cursor_start_days_ago=0,
            expected_first_build={2: 1, 1: 1, 0: 1},
            expected_second_build={2: 2, 1: 2, 0: 2},
        ),
        RollingWindowBuildTestCase(
            description="a zero lookback first-builds from cursor_start, and each run replaces only today",
            lookback="0d",
            cursor_start_line='\n      cursor_start "{start}",',
            cursor_start_days_ago=3,
            expected_first_build={3: 1, 2: 1, 1: 1, 0: 1},
            expected_second_build={3: 1, 2: 1, 1: 1, 0: 2},
        ),
        RollingWindowBuildTestCase(
            description="a zero lookback without cursor_start covers only today",
            lookback="0d",
            cursor_start_line="",
            cursor_start_days_ago=0,
            expected_first_build={0: 1},
            expected_second_build={0: 2},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_rolling_window_model_when_building_twice_then_the_current_period_is_replaced(
    test_case: RollingWindowBuildTestCase, tmp_path: Path
) -> None:
    today: date = datetime.now(UTC).date()
    cursor_start: str = test_case.cursor_start_line.format(
        start=today - timedelta(days=test_case.cursor_start_days_ago)
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="rolling_events",
        repo_files=rolling_window_project_files(
            _MODEL.format(cursor_start=cursor_start, lookback=test_case.lookback),
            rolling_window_seed(today, 1),
        ),
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    first_rows: dict[int, int] = rolling_window_rows(project_dir, today)
    (project_dir / "sql/seeds/events.csv").write_text(rolling_window_seed(today, 2))
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert second.returncode == 0, second.stdout + second.stderr
    second_rows: dict[int, int] = rolling_window_rows(project_dir, today)

    assert first_rows == test_case.expected_first_build
    assert second_rows == test_case.expected_second_build


@pytest.mark.parametrize(
    "test_case",
    [
        RollingWindowPlanFailureTestCase(
            description="a lookback without a unit fails the plan instead of building an empty window",
            lookback='"0"',
            expected_error="cannot resolve the rolling_window range",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unresolvable_rolling_window_when_building_then_the_plan_fails(
    test_case: RollingWindowPlanFailureTestCase, tmp_path: Path
) -> None:
    today: date = datetime.now(UTC).date()
    model: str = _MODEL.format(
        cursor_start=f'\n      cursor_start "{today - timedelta(days=2)}",',
        lookback=test_case.lookback,
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="rolling_events",
        repo_files=rolling_window_project_files(model, rolling_window_seed(today, 1)),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert result.returncode != 0, result.stdout + result.stderr
    assert test_case.expected_error in result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        PinnedClockRollingWindowTestCase(
            description="allowing partial periods loads the period in progress",
            lookback="1d",
            options="\n      allow_partial_period true,",
            builds=(PinnedClockBuild("midday build", 0, "12:00", 1, _BUILD),),
            expected_rows=({1: 1, 0: 1},),
        ),
        PinnedClockRollingWindowTestCase(
            description="a period loads only once it has ended",
            lookback="0d",
            options=_COMPLETE_PERIODS,
            builds=(
                PinnedClockBuild("build a minute before midnight", 0, "23:59", 1, _BUILD),
                PinnedClockBuild("build a minute after midnight", 1, "00:01", 2, _BUILD),
            ),
            expected_rows=({1: 1}, {1: 1, 0: 2}),
        ),
        PinnedClockRollingWindowTestCase(
            description="after missed days the lookback before the last ended period reloads",
            lookback="3d",
            options=_COMPLETE_PERIODS,
            builds=(
                PinnedClockBuild("first build", 0, "12:00", 1, _BUILD),
                PinnedClockBuild("build three days later", 3, "12:00", 2, _BUILD),
            ),
            expected_rows=(
                {4: 1, 3: 1, 2: 1, 1: 1},
                {4: 1, 3: 1, 2: 1, 1: 2, 0: 2, -1: 2, -2: 2},
            ),
        ),
        PinnedClockRollingWindowTestCase(
            description="a full refresh rebuilds from cursor_start through the last ended period",
            lookback="1d",
            options='\n      cursor_start "{start}",' + _COMPLETE_PERIODS,
            builds=(
                PinnedClockBuild("first build", 0, "12:00", 1, _BUILD),
                PinnedClockBuild("full refresh", 0, "12:00", 2, _FULL_REFRESH),
            ),
            expected_rows=({5: 1, 4: 1, 3: 1, 2: 1, 1: 1}, {5: 2, 4: 2, 3: 2, 2: 2, 1: 2}),
        ),
        PinnedClockRollingWindowTestCase(
            description="a cursor_start inside the period in progress builds an empty table",
            lookback="1d",
            options='\n      cursor_start "{day_zero} 06:00:00",' + _COMPLETE_PERIODS,
            builds=(PinnedClockBuild("first build", 0, "12:00", 1, _BUILD),),
            expected_rows=({},),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_rolling_window_at_a_pinned_clock_when_building_then_only_allowed_periods_load(
    test_case: PinnedClockRollingWindowTestCase, tmp_path: Path
) -> None:
    day_zero: date = datetime.now(UTC).date() - timedelta(days=10)
    plugin_dir: Path = tmp_path / "clock"
    write_pinned_clock_plugin(directory=plugin_dir)
    model: str = _MODEL.format(
        cursor_start=test_case.options.format(
            start=day_zero - timedelta(days=5), day_zero=day_zero
        ),
        lookback=test_case.lookback,
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="rolling_events",
        repo_files=rolling_window_project_files(model, pinned_clock_seed(day_zero, 1)),
    )

    rows_after_each_build: list[dict[int, int]] = []
    build: PinnedClockBuild
    for build in test_case.builds:
        (project_dir / "sql/seeds/events.csv").write_text(
            pinned_clock_seed(day_zero, build.seed_value)
        )
        clock: str = f"{day_zero + timedelta(days=build.day)}T{build.time}:00+00:00"
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=build.command,
            project_dir=project_dir,
            env={"PYTHONPATH": str(plugin_dir), PINNED_CLOCK_ENV: clock},
        )
        assert result.returncode == 0, build.description + result.stdout + result.stderr
        rows_after_each_build.append(rolling_window_rows(project_dir, day_zero))

    assert tuple(rows_after_each_build) == test_case.expected_rows
