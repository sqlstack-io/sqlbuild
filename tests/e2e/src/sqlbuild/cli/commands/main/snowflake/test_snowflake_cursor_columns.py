"""Snowflake e2e: an incremental model loads every row whatever its cursor column's type and grain."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeCursorColumnE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    execute_snowflake_sql,
    fetch_snowflake_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name

GRAINS: tuple[str, ...] = ("second", "minute", "hour", "day", "month", "year")


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeCursorColumnE2ETestCase(
            description="a DATE cursor keeps the newest day",
            column_type="DATE",
            rows=("(1, '2026-12-10')", "(2, '2026-12-20')"),
            later_row="(3, '2026-12-22')",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        SnowflakeCursorColumnE2ETestCase(
            description="a TIMESTAMP_NTZ cursor keeps the newest second",
            column_type="TIMESTAMP_NTZ",
            rows=("(1, '2026-12-10 08:00:00')", "(2, '2026-12-20 23:59:59')"),
            later_row="(3, '2026-12-22 00:00:00')",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        SnowflakeCursorColumnE2ETestCase(
            description="a TIMESTAMP_TZ cursor keeps the newest instant",
            column_type="TIMESTAMP_TZ",
            rows=("(1, '2026-12-10 08:00:00 +00:00')", "(2, '2026-12-20 23:59:59 -08:00')"),
            later_row="(3, '2026-12-22 00:00:00 +05:30')",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_column_when_building_incrementally_on_snowflake_then_every_grain_loads_every_row(
    tmp_path: Path, test_case: SnowflakeCursorColumnE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_cursor_columns")
    raw_schema_name: str = f"{schema_name}_RAW"
    execute_snowflake_sql(schema_name=raw_schema_name, sql=f"CREATE SCHEMA {raw_schema_name}")
    execute_snowflake_sql(
        schema_name=raw_schema_name,
        sql=f"CREATE TABLE {raw_schema_name}.raw_orders (id NUMBER, updated_at {test_case.column_type})",
    )
    execute_snowflake_sql(
        schema_name=raw_schema_name,
        sql=f"INSERT INTO {raw_schema_name}.raw_orders VALUES {', '.join(test_case.rows)}",
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_cursor_columns",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_cursor_columns", schema_name=schema_name
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
                f"    schema: {raw_schema_name}\n    table: raw_orders\n"
            ),
            **{
                f"sql/models/orders_{grain}.sql": (
                    f"MODEL (description 'Orders by {grain}.', materialized incremental,\n"
                    "  incremental_strategy merge, unique_key [id], cursor updated_at,\n"
                    f"  cursor_type timestamp, cursor_grain {grain});\n\n"
                    'SELECT id, updated_at FROM __source("raw_orders")\n'
                )
                for grain in GRAINS
            },
        },
    )

    def loaded_ids() -> dict[str, tuple[int, ...]]:
        return {grain: _model_ids(schema_name=schema_name, grain=grain) for grain in GRAINS}

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        assert loaded_ids() == dict.fromkeys(GRAINS, test_case.expected_first_ids)
        execute_snowflake_sql(
            schema_name=raw_schema_name,
            sql=f"INSERT INTO {raw_schema_name}.raw_orders VALUES {test_case.later_row}",
        )
        later: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert later.returncode == 0, later.stdout + later.stderr
        assert loaded_ids() == dict.fromkeys(GRAINS, test_case.expected_later_ids)
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
        cleanup_snowflake_schema(schema_name=raw_schema_name)


def _model_ids(*, schema_name: str, grain: str) -> tuple[int, ...]:
    """The ids the model built at `grain` holds, in order."""

    rows = fetch_snowflake_rows(
        schema_name=schema_name, sql=f"SELECT id FROM {schema_name}.orders_{grain} ORDER BY id"
    )
    return tuple(int(row[0]) for row in rows)
