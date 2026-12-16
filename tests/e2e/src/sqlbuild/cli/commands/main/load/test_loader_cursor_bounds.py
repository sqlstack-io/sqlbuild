"""Real-CLI coverage of a bounded load of a loader SQLLoad runs: the window in its cursor's type."""

from __future__ import annotations

import datetime
import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.load._test_types import (
    IntermediateLoaderCursorBoundsE2ETestCase,
    LoaderCursorBoundsE2ETestCase,
    RerunLoadE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.load.helpers import (
    FAIL_MARKER_FILE,
    LOADER_CALLS_FILE,
    build_cursor_bounds_project_files,
    build_intermediate_cursor_bounds_project_files,
    build_rerun_load_project_files,
    declared_cursor_columns,
    latest_recalled_run_id,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_DAYS: str = "[datetime.date(2026, 1, day) for day in range(1, 7)]"
_MIDNIGHTS: str = "[datetime.datetime(2026, 1, day) for day in range(1, 7)]"
_FULL_CALL: str = "None None"
_FAILED_CALL: str = "2 5 b7"


_DAY_KEYS: tuple[datetime.date, ...] = tuple(datetime.date(2026, 1, day) for day in range(1, 7))
_MIDNIGHT_KEYS: tuple[datetime.datetime, ...] = tuple(
    datetime.datetime(2026, 1, day) for day in range(1, 7)
)
_INTEGER_KEYS: tuple[int, ...] = tuple(range(1, 7))
_WINDOW_PASSES: tuple[str, ...] = ("full", "bounded", "bounded", "bounded", "full", "full")
_FULL_PASSES: tuple[str, ...] = ("full",) * 6
_UNCHANGED_DAYS: tuple[tuple[object, ...], ...] = tuple(zip(_DAY_KEYS, _FULL_PASSES, strict=True))


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderCursorBoundsE2ETestCase(
            description="a DATE cursor's window loads its dates through the end date",
            columns=declared_cursor_columns(cursor_type="DATE"),
            values=_DAYS,
            bounds=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-04"),
            expected_return_code=0,
            expected_fragment="rows=3",
            expected_calls=(_FULL_CALL, "datetime.date(2026, 1, 2) datetime.date(2026, 1, 5)"),
            expected_rows=tuple(zip(_DAY_KEYS, _WINDOW_PASSES, strict=True)),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="a timestamp cursor's window loads its timestamps, the end excluded",
            columns=declared_cursor_columns(cursor_type="TIMESTAMP"),
            values=_MIDNIGHTS,
            bounds=(
                "--start-cursor",
                "2026-01-02T00:00:00",
                "--end-cursor",
                "2026-01-05T00:00:00",
            ),
            expected_return_code=0,
            expected_fragment="rows=3",
            expected_calls=(
                _FULL_CALL,
                "datetime.datetime(2026, 1, 2, 0, 0) datetime.datetime(2026, 1, 5, 0, 0)",
            ),
            expected_rows=tuple(zip(_MIDNIGHT_KEYS, _WINDOW_PASSES, strict=True)),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="an integer cursor's window loads its integers, the end excluded",
            columns=declared_cursor_columns(cursor_type="BIGINT"),
            values="list(range(1, 7))",
            bounds=("--start-cursor", "2", "--end-cursor", "5"),
            expected_return_code=0,
            expected_fragment="rows=3",
            expected_calls=(_FULL_CALL, "2 5"),
            expected_rows=tuple(zip(_INTEGER_KEYS, _WINDOW_PASSES, strict=True)),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="a time of day for a DATE cursor is refused before the loader runs",
            columns=declared_cursor_columns(cursor_type="DATE"),
            values=_DAYS,
            bounds=("--start-cursor", "2026-01-02T05:00:00"),
            expected_return_code=1,
            expected_fragment=(
                "loader 'raw_sales' has cursor sale_key of type DATE, but --start-cursor "
                "2026-01-02T05:00:00 has a time of day"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=_UNCHANGED_DAYS,
        ),
        LoaderCursorBoundsE2ETestCase(
            description="integer bounds for a DATE cursor are refused before the loader runs",
            columns=declared_cursor_columns(cursor_type="DATE"),
            values=_DAYS,
            bounds=("--start-cursor-int", "2", "--end-cursor-int", "5"),
            expected_return_code=1,
            expected_fragment=(
                "loader 'raw_sales' has cursor sale_key of type DATE, but "
                "--start-cursor/--end-cursor are integers"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=_UNCHANGED_DAYS,
        ),
        LoaderCursorBoundsE2ETestCase(
            description="timestamp bounds for an integer cursor are refused before the loader runs",
            columns=declared_cursor_columns(cursor_type="BIGINT"),
            values="list(range(1, 7))",
            bounds=("--start-cursor", "2026-01-02"),
            expected_return_code=1,
            expected_fragment=(
                "loader 'raw_sales' has cursor sale_key of type BIGINT, but "
                "--start-cursor/--end-cursor are timestamps"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=tuple(zip(_INTEGER_KEYS, _FULL_PASSES, strict=True)),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="a DECIMAL cursor's window loads its numbers, the end excluded",
            columns=declared_cursor_columns(cursor_type="DECIMAL(10,2)"),
            values="[decimal.Decimal(key) for key in range(1, 7)]",
            bounds=("--start-cursor", "2", "--end-cursor", "5"),
            expected_return_code=0,
            expected_fragment="rows=3",
            expected_calls=(_FULL_CALL, "Decimal('2') Decimal('5')"),
            expected_rows=tuple(
                zip((Decimal(key) for key in _INTEGER_KEYS), _WINDOW_PASSES, strict=True)
            ),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="a text cursor is refused before the loader runs",
            columns=declared_cursor_columns(cursor_type="VARCHAR"),
            values="[f'2026-01-0{day}' for day in range(1, 7)]",
            bounds=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-05"),
            expected_return_code=1,
            expected_fragment=(
                "loader 'raw_sales' has cursor sale_key of type VARCHAR, which "
                "--start-cursor/--end-cursor can't bound: its values compare as text"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=tuple(
                zip((f"2026-01-0{day}" for day in range(1, 7)), _FULL_PASSES, strict=True)
            ),
        ),
        LoaderCursorBoundsE2ETestCase(
            description="a table SQLLoad plans but can't load fails the loader, naming the table",
            columns="",
            values=_DAYS,
            bounds=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-05"),
            expected_return_code=1,
            expected_fragment="main.raw_sales: --start-cursor-ts 2026-01-02T00:00:00 has a time",
            expected_calls=(_FULL_CALL,),
            expected_rows=_UNCHANGED_DAYS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaded_cursor_loader_when_loading_a_window_then_it_loads_the_window_or_fails(
    tmp_path: Path, test_case: LoaderCursorBoundsE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_cursor_bounds_project_files(
            columns=test_case.columns, values=test_case.values
        ),
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load"), project_dir=project_dir
    )
    bounded: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", *test_case.bounds), project_dir=project_dir
    )

    assert first.returncode == 0, first.stdout + first.stderr
    output: str = bounded.stdout + bounded.stderr
    assert bounded.returncode == test_case.expected_return_code, output
    assert test_case.expected_fragment in output
    calls: list[str] = (project_dir / LOADER_CALLS_FILE).read_text().splitlines()
    assert tuple(calls) == test_case.expected_calls
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "cursor_bounds.duckdb",
        sql="SELECT sale_key, pass FROM raw_sales ORDER BY sale_key",
    )
    assert tuple(rows) == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        IntermediateLoaderCursorBoundsE2ETestCase(
            description="a text cursor on an intermediate loader is refused before it runs",
            cursor_type="VARCHAR",
            values="[f'2026-01-0{day}' for day in range(1, 7)]",
            bounds=("--start-cursor", "2026-01-02"),
            expected_fragment=(
                "loader 'fetch_sales' has cursor sale_key of type VARCHAR, which "
                "--start-cursor/--end-cursor can't bound: its values compare as text"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=tuple(
                zip((f"2026-01-0{day}" for day in range(1, 7)), _FULL_PASSES, strict=True)
            ),
        ),
        IntermediateLoaderCursorBoundsE2ETestCase(
            description="a time of day for an intermediate DATE cursor is refused before it runs",
            cursor_type="DATE",
            values=_DAYS,
            bounds=("--start-cursor", "2026-01-02T05:00:00"),
            expected_fragment=(
                "loader 'fetch_sales' has cursor sale_key of type DATE, but --start-cursor "
                "2026-01-02T05:00:00 has a time of day"
            ),
            expected_calls=(_FULL_CALL,),
            expected_rows=_UNCHANGED_DAYS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_intermediate_cursor_loader_when_its_window_is_refused_then_it_never_runs(
    tmp_path: Path, test_case: IntermediateLoaderCursorBoundsE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_intermediate_cursor_bounds_project_files(
            cursor_type=test_case.cursor_type, values=test_case.values
        ),
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load"), project_dir=project_dir
    )
    bounded: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", *test_case.bounds), project_dir=project_dir
    )

    assert first.returncode == 0, first.stdout + first.stderr
    output: str = bounded.stdout + bounded.stderr
    assert bounded.returncode == 1, output
    assert test_case.expected_fragment in output
    calls: list[str] = (project_dir / LOADER_CALLS_FILE).read_text().splitlines()
    assert tuple(calls) == test_case.expected_calls
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "cursor_bounds.duckdb",
        sql="SELECT sale_key, pass FROM raw_sales ORDER BY sale_key",
    )
    assert tuple(rows) == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        RerunLoadE2ETestCase(
            description="failed: reloads the failed load's window with its variables",
            arguments=("--select", "failed:{run}"),
            expected_calls=(_FAILED_CALL, _FAILED_CALL),
            expected_rows=((2, "bounded"), (3, "bounded"), (4, "bounded")),
        ),
        RerunLoadE2ETestCase(
            description="a typed --vars key wins and the run's window still applies",
            arguments=("--select", "failed:{run}", "--vars", '{"batch": "b8"}'),
            expected_calls=(_FAILED_CALL, "2 5 b8"),
            expected_rows=((2, "bounded"), (3, "bounded"), (4, "bounded")),
        ),
        RerunLoadE2ETestCase(
            description="--no-inherit reloads with only the command's own settings",
            arguments=("--select", "failed:{run}", "--no-inherit"),
            expected_calls=(_FAILED_CALL, "None None default"),
            expected_rows=tuple((value, "full") for value in range(1, 7)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_cursor_load_when_rerun_from_its_failures_then_it_starts_from_its_settings(
    tmp_path: Path, test_case: RerunLoadE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_rerun_load_project_files(),
    )
    marker: Path = project_dir / FAIL_MARKER_FILE
    marker.parent.mkdir(parents=True, exist_ok=True)
    marker.touch()
    failed: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "load",
            "--start-cursor",
            "2",
            "--end-cursor",
            "5",
            "--vars",
            '{"batch": "b7"}',
        ),
        project_dir=project_dir,
    )
    run_id: str = latest_recalled_run_id(project_dir)
    marker.unlink()

    rerun: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "load",
            *(argument.replace("{run}", run_id) for argument in test_case.arguments),
        ),
        project_dir=project_dir,
    )

    assert (failed.returncode, rerun.returncode) == (1, 0), (
        failed.stdout + failed.stderr + rerun.stdout + rerun.stderr
    )
    calls: list[str] = (project_dir / LOADER_CALLS_FILE).read_text().splitlines()
    assert tuple(calls) == test_case.expected_calls
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "cursor_bounds.duckdb",
        sql="SELECT sale_key, pass FROM raw_sales ORDER BY sale_key",
    )
    assert tuple(rows) == test_case.expected_rows
