"""A TIMESTAMP-cursor loader on ClickHouse reloads from its table's maximum and loads a window, and
refuses a cursor whose values the load would cut."""

from __future__ import annotations

import datetime
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseLoaderCursorBoundsE2ETestCase,
    ClickHouseMillisecondCursorLoaderE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.main.load.helpers import (
    LOADER_CALLS_FILE,
    build_cursor_bounds_project_files,
    declared_cursor_columns,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseLoaderCursorBoundsE2ETestCase(
            description="a TIMESTAMP cursor reads its DateTime maximum, then its window through the end date",
            bounds=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-04"),
            expected_calls=(
                "None None",
                "datetime.datetime(2026, 1, 6, 0, 0) None",
                "datetime.datetime(2026, 1, 2, 0, 0) datetime.datetime(2026, 1, 5, 0, 0)",
            ),
            expected_rows=tuple(
                (datetime.datetime(2026, 1, day), mark)
                for day, mark in enumerate(
                    ("full", "bounded", "bounded", "bounded", "full", "full"), start=1
                )
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_timestamp_cursor_loader_when_loading_into_clickhouse_then_each_load_reads_its_window(
    tmp_path: Path,
    test_case: ClickHouseLoaderCursorBoundsE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_cursor_bounds")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_cursor_bounds_project_files(
            columns=declared_cursor_columns(cursor_type="TIMESTAMP"),
            values="[datetime.datetime(2026, 1, day) for day in range(1, 7)]",
        ),
    )
    (project_dir / "sqlbuild_project.toml").write_text(
        build_clickhouse_project_toml(
            project_name="cursor_bounds", schema_name=schema_name, config=clickhouse_e2e_config
        ),
        encoding="utf-8",
    )
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)

    try:
        loads: list[subprocess.CompletedProcess[str]] = [
            run_sqb(command=("--no-color", "load", *bounds), project_dir=project_dir)
            for bounds in ((), (), test_case.bounds)
        ]
        rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT sale_key, pass FROM {schema_name}.raw_sales ORDER BY sale_key",
        )

        assert [load.returncode for load in loads] == [0, 0, 0], "\n".join(
            load.stdout + load.stderr for load in loads
        )
        calls: list[str] = (project_dir / LOADER_CALLS_FILE).read_text().splitlines()
        assert tuple(calls) == test_case.expected_calls
        assert rows == test_case.expected_rows
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseMillisecondCursorLoaderE2ETestCase(
            description="whole milliseconds load into the exporter's DateTime64(3) cursor column",
            microsecond=123000,
            project_settings="",
            expected_exit_code=0,
            expected_fragment="",
            expected_rows=(("2026-01-01 00:00:00.123", "full"),),
        ),
        ClickHouseMillisecondCursorLoaderE2ETestCase(
            description="finer digits fail the load by default",
            microsecond=123456,
            project_settings="",
            expected_exit_code=1,
            expected_fragment="can't hold 2026-01-01 00:00:00.123456",
            expected_rows=(),
        ),
        ClickHouseMillisecondCursorLoaderE2ETestCase(
            description="truncate is refused for the cursor once the loader's rows show it",
            microsecond=123456,
            project_settings='on_sub_millisecond = "truncate"\n',
            expected_exit_code=1,
            expected_fragment="cursor_column sale_key loads into the table's",
            expected_rows=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_cursor_into_a_millisecond_clickhouse_column_when_loading_then_cut_cursors_are_refused(
    tmp_path: Path,
    test_case: ClickHouseMillisecondCursorLoaderE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_ms_cursor")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_cursor_bounds_project_files(
            columns="",
            values=f"[datetime.datetime(2026, 1, 1, 0, 0, 0, {test_case.microsecond})]",
        ),
    )
    (project_dir / "sqlbuild_project.toml").write_text(
        build_clickhouse_project_toml(
            project_name="cursor_bounds",
            schema_name=schema_name,
            config=clickhouse_e2e_config,
            extra=f"\n[settings]\n{test_case.project_settings}",
        ),
        encoding="utf-8",
    )
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)

    try:
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"CREATE TABLE {schema_name}.raw_sales (sale_key DateTime64(3), pass String) "
                "ENGINE = MergeTree ORDER BY sale_key",
            ),
        )
        load: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "load"), project_dir=project_dir
        )
        output: str = " ".join((load.stdout + load.stderr).split())
        rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT toString(sale_key), pass FROM {schema_name}.raw_sales ORDER BY sale_key",
        )

        assert (load.returncode, rows) == (test_case.expected_exit_code, test_case.expected_rows), (
            output
        )
        assert test_case.expected_fragment in output, output
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
