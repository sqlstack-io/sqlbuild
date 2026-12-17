"""Real-CLI coverage of the cursor window a self-managed loader sees, and of window refusals."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.load._test_types import (
    LoaderCursorWindowRefusalE2ETestCase,
    LoaderWindowSettingE2ETestCase,
    MixedCursorBuildE2ETestCase,
    SelfManagedCursorWindowE2ETestCase,
    SqlStageUnboundedLoaderE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.load.helpers import (
    build_mixed_cursor_project_files,
    build_round_trip_cursor_project_files,
    build_self_managed_cursor_project_files,
    write_mixed_cursor_orders,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_DATABASE: str = "source_loader_schema_behavior.duckdb"


@pytest.mark.parametrize(
    "test_case",
    [
        SelfManagedCursorWindowE2ETestCase(
            description="without window flags a later load starts at the target's cursor",
            cursor_column="load_seq",
            first_command=("--no-color", "load", "--select", "raw_events"),
            second_command=("--no-color", "load", "--select", "raw_events"),
            expected_windows=((1, "None", "None"), (2, "1", "None")),
        ),
        SelfManagedCursorWindowE2ETestCase(
            description="--start-cursor and --end-cursor set the window, the end included",
            cursor_column="load_seq",
            first_command=("--no-color", "load", "--select", "raw_events"),
            second_command=(
                "--no-color",
                "load",
                "--select",
                "raw_events",
                "--start-cursor",
                "7",
                "--end-cursor",
                "9",
            ),
            expected_windows=((1, "None", "None"), (2, "7", "10")),
        ),
        SelfManagedCursorWindowE2ETestCase(
            description="a cursor column that needs quoting is read as one name",
            cursor_column="Load Seq",
            first_command=("--no-color", "load", "--select", "raw_events"),
            second_command=("--no-color", "load", "--select", "raw_events"),
            expected_windows=((1, "None", "None"), (2, "1", "None")),
        ),
        SelfManagedCursorWindowE2ETestCase(
            description="a timestamp --start-cursor without an offset arrives in UTC",
            cursor_column="load_seq",
            first_command=("--no-color", "load", "--select", "raw_events"),
            second_command=(
                "--no-color",
                "load",
                "--select",
                "raw_events",
                "--start-cursor",
                "2026-01-01T00:00:00",
            ),
            expected_windows=((1, "None", "None"), (2, "2026-01-01 00:00:00+00:00", "None")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_self_managed_cursor_loader_when_loading_twice_then_it_sees_its_window(
    tmp_path: Path, test_case: SelfManagedCursorWindowE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=build_self_managed_cursor_project_files(
            cursor_column=test_case.cursor_column, options=""
        ),
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.first_command, project_dir=project_dir
    )
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.second_command, project_dir=project_dir
    )

    assert first.returncode == 0, first.stdout + first.stderr
    assert second.returncode == 0, second.stdout + second.stderr
    windows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / _DATABASE,
        sql=(
            f'SELECT "{test_case.cursor_column}", seen_start, seen_end FROM raw_events '
            f'ORDER BY "{test_case.cursor_column}"'
        ),
    )
    assert tuple(windows) == test_case.expected_windows


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderCursorWindowRefusalE2ETestCase(
            description="a window flag with a loader that declares no cursor_column is refused",
            repo_files=build_self_managed_cursor_project_files(
                cursor_column="load_seq", options=""
            ),
            command=("--no-color", "load", "--start-cursor", "1", "--end-cursor", "5"),
            expected_return_code=1,
            expected_error_fragment="loader 'raw_codes' declares no cursor_column",
            expected_loaded_tables=(),
        ),
        LoaderCursorWindowRefusalE2ETestCase(
            description="a build whose selected nodes take no cursor refuses the window",
            repo_files=build_self_managed_cursor_project_files(
                cursor_column="load_seq", options=""
            ),
            command=("--no-color", "build", "--select", "raw_codes", "--start-cursor", "1"),
            expected_return_code=1,
            expected_error_fragment="no selected node uses a cursor, so the window would be ignored",
            expected_loaded_tables=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_without_cursor_when_loading_with_a_window_then_the_run_is_refused(
    tmp_path: Path, test_case: LoaderCursorWindowRefusalE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=test_case.repo_files,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == test_case.expected_return_code, result.stdout + result.stderr
    assert test_case.expected_error_fragment in result.stdout + result.stderr
    tables: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / _DATABASE,
        sql="SELECT table_name FROM information_schema.tables WHERE table_name LIKE 'raw_%'",
    )
    assert tuple(tables) == test_case.expected_loaded_tables


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderWindowSettingE2ETestCase(
            description=f"{setting} on a loader that writes its own table fails to compile",
            option=option,
            expected_error_fragment=(
                f"@loader 'raw_events': {setting} shapes the cursor window SQLLoad gives a "
                "loader it runs, and this loader writes its own table; add a write_strategy so "
                f"SQLLoad runs it, or drop {setting}"
            ),
        )
        for setting, option in (
            ("cursor_start", ', cursor_start="1"'),
            ("lookback", ', lookback="1 day"'),
            ("timezone", ', timezone="Europe/Paris"'),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_window_setting_on_a_self_managed_loader_when_compiling_then_it_is_refused(
    tmp_path: Path, test_case: LoaderWindowSettingE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=build_self_managed_cursor_project_files(
            cursor_column="load_seq", options=test_case.option
        ),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    assert result.returncode == 1, result.stdout + result.stderr
    assert test_case.expected_error_fragment in result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        MixedCursorBuildE2ETestCase(
            description=(
                "a windowed build loads a loader without a cursor whole, replays only the "
                "window's day and bounds the cursor loader, while sqb load refuses it"
            ),
            first_order_ids=(1, 2, 3),
            second_order_ids=(11, 12, 13),
            window=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-02"),
            expected_plan_fragment="raw_orders           table (unbounded: no cursor_column)",
            expected_orders=((11,), (12,), (13,)),
            expected_daily_orders=((1, "2026-01-01"), (12, "2026-01-02"), (3, "2026-01-03")),
            expected_windows=(
                "None|None",
                "2026-01-02 00:00:00|2026-01-03 00:00:00",
                "2026-01-02 00:00:00|2026-01-03 00:00:00",
            ),
            expected_load_error_fragment="loader 'raw_orders' declares no cursor_column",
        ),
        MixedCursorBuildE2ETestCase(
            description=(
                "an end with a time stops the cursor loader and the daily model at that time, "
                "leaving the next day alone"
            ),
            first_order_ids=(1, 2, 3),
            second_order_ids=(11, 12, 13),
            window=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-02T12:00:00"),
            expected_plan_fragment="raw_orders           table (unbounded: no cursor_column)",
            expected_orders=((11,), (12,), (13,)),
            expected_daily_orders=((1, "2026-01-01"), (12, "2026-01-02"), (3, "2026-01-03")),
            expected_windows=(
                "None|None",
                "2026-01-02 00:00:00|2026-01-02 12:00:00",
                "2026-01-02 00:00:00|2026-01-02 12:00:00",
            ),
            expected_load_error_fragment="loader 'raw_orders' declares no cursor_column",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_window_and_a_loader_without_cursor_when_building_then_it_loads_unbounded(
    tmp_path: Path, test_case: MixedCursorBuildE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="mixed_cursor",
        repo_files=build_mixed_cursor_project_files(),
    )
    orders_file: Path = tmp_path / "orders.json"
    windows_file: Path = tmp_path / "windows.txt"
    env: dict[str, str] = {"ORDERS_FILE": str(orders_file), "WINDOWS_FILE": str(windows_file)}
    write_mixed_cursor_orders(orders_file=orders_file, order_ids=test_case.first_order_ids)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir, env=env
    )
    assert first.returncode == 0, first.stdout + first.stderr
    write_mixed_cursor_orders(orders_file=orders_file, order_ids=test_case.second_order_ids)

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.window), project_dir=project_dir, env=env
    )
    refused: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", *test_case.window), project_dir=project_dir, env=env
    )
    loaded: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", "--select", "raw_payments", *test_case.window),
        project_dir=project_dir,
        env=env,
    )

    assert second.returncode == 0, second.stdout + second.stderr
    assert test_case.expected_plan_fragment in second.stdout, second.stdout
    database: Path = project_dir / "mixed_cursor.duckdb"
    orders: list[tuple[object, ...]] = query_duckdb(
        db_path=database, sql="SELECT order_id FROM raw_orders ORDER BY order_id"
    )
    assert tuple(orders) == test_case.expected_orders
    daily_orders: list[tuple[object, ...]] = query_duckdb(
        db_path=database,
        sql="SELECT order_id, CAST(ordered_at AS DATE)::VARCHAR FROM daily_orders ORDER BY 2",
    )
    assert tuple(daily_orders) == test_case.expected_daily_orders
    assert refused.returncode == 1, refused.stdout + refused.stderr
    assert test_case.expected_load_error_fragment in refused.stdout + refused.stderr
    assert loaded.returncode == 0, loaded.stdout + loaded.stderr
    assert tuple(windows_file.read_text().splitlines()) == test_case.expected_windows


@pytest.mark.parametrize(
    "test_case",
    [
        SqlStageUnboundedLoaderE2ETestCase(
            description=(
                "a windowed build loads a SQL-stage loader without a cursor whole and the "
                "self-managed loader in the window"
            ),
            command=("--no-color", "build", "--start-cursor", "5"),
            expected_scores=((1, 10),),
            expected_event_windows=(("5", "None"),),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_window_and_a_sql_stage_loader_without_cursor_when_building_then_both_load(
    tmp_path: Path, test_case: SqlStageUnboundedLoaderE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=build_round_trip_cursor_project_files(),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    database: Path = project_dir / _DATABASE
    scores: list[tuple[object, ...]] = query_duckdb(
        db_path=database, sql="SELECT order_id, score FROM raw_scores"
    )
    assert tuple(scores) == test_case.expected_scores
    windows: list[tuple[object, ...]] = query_duckdb(
        db_path=database, sql="SELECT seen_start, seen_end FROM raw_events"
    )
    assert tuple(windows) == test_case.expected_event_windows
