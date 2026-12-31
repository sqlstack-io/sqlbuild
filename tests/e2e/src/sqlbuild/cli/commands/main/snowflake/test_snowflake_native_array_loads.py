"""Real-warehouse e2e: a loader's lists load into a Snowflake native("ARRAY") column as their elements."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    FloatArrayLoadE2ETestCase,
    NativeArrayLoadE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    fetch_snowflake_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
    stringify_warehouse_rows,
)
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name

_SOURCE: str = (
    "sources:\n"
    "  - name: scores\n    description: Scores per item.\n"
    "    managed: true\n"
    "    columns:\n"
    "      - name: id\n        type: INTEGER\n"
    "      - name: scores\n        type: 'native(\"ARRAY\")'\n"
)
_LOADER: str = (
    "import pyarrow as pa\n"
    "from sqlbuild.loaders import loader\n\n"
    "@loader(write_strategy='replace')\n"
    "def scores(ctx):\n"
    '    """Scores per item."""\n'
    "    yield pa.table({{'id': pa.array([1, 2], pa.int64()), 'scores': {arrow_column}}})\n"
)

_FLOAT_ARRAY_SOURCE: str = (
    "sources:\n"
    "  - name: scores\n    description: Scores per item.\n"
    "    managed: true\n"
    "    columns:\n"
    "      - name: id\n        type: INTEGER\n"
    "      - name: scores\n        type: array(float)\n"
)
_FLOAT_ARRAY_LOADER: str = (
    "import pyarrow as pa\n"
    "from sqlbuild.loaders import loader\n\n"
    "@loader(write_strategy='replace')\n"
    "def scores(ctx):\n"
    '    """Scores per item."""\n'
    "    yield pa.table({'id': pa.array([1], pa.int64()),\n"
    "                    'scores': pa.array([[1.0, 0.25, -0.0]], pa.list_(pa.float64()))})\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        NativeArrayLoadE2ETestCase(
            description="an Arrow float list loads as its elements",
            arrow_column="pa.array([[0.25, 1.0], []], pa.list_(pa.float64()))",
            expected_return_code=0,
            expected_fragment="",
            rows_sql="SELECT id, ARRAY_SIZE(scores), scores[0]::FLOAT FROM {table} ORDER BY id",
            expected_rows=(("1", "2", "0.25"), ("2", "0", None)),
        ),
        NativeArrayLoadE2ETestCase(
            description="text that isn't JSON fails the load, naming the column, and loads no rows",
            arrow_column="pa.array(['[1, 2]', 'not json'], pa.string())",
            expected_return_code=1,
            expected_fragment='column scores: row 2 of a batch holds "not json", which isn\'t JSON',
            rows_sql=(
                "SELECT COUNT(*) FROM INFORMATION_SCHEMA.TABLES "
                "WHERE TABLE_SCHEMA = UPPER('{schema}') AND ROW_COUNT > 0 "
                "AND NOT STARTSWITH(TABLE_NAME, '_SQLBUILD')"
            ),
            expected_rows=(("0",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_native_array_source_column_when_loading_on_snowflake_then_each_value_loads_as_json(
    tmp_path: Path, test_case: NativeArrayLoadE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_native_array")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_native_array",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_native_array", schema_name=schema_name
            ),
            "sql/sources/raw.yml": _SOURCE,
            "python/nodes/loaders/scores/loader.py": _LOADER.format(
                arrow_column=test_case.arrow_column
            ),
        },
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "load"), project_dir=project_dir
        )

        assert result.returncode == test_case.expected_return_code, result.stdout + result.stderr
        assert test_case.expected_fragment in result.stdout + result.stderr, (
            result.stdout + result.stderr
        )
        rows: tuple[tuple[object, ...], ...] = fetch_snowflake_rows(
            schema_name=schema_name,
            sql=test_case.rows_sql.format(
                table=relation_name(schema_name=schema_name, name="scores"), schema=schema_name
            ),
        )
        assert stringify_warehouse_rows(rows) == test_case.expected_rows
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)


@pytest.mark.parametrize(
    "test_case",
    [
        FloatArrayLoadE2ETestCase(
            description="1.0, 0.25 and -0.0 each load as a double holding the value",
            expected_rows=(
                ("0", "DOUBLE", "1.0", "1.000000000000000e+00"),
                ("1", "DOUBLE", "0.25", "2.500000000000000e-01"),
                ("2", "DOUBLE", "-0.0", "-0.000000000000000e+00"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_array_float_column_when_loading_on_snowflake_then_every_element_is_a_double(
    tmp_path: Path, test_case: FloatArrayLoadE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_float_array")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_float_array",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_float_array", schema_name=schema_name
            ),
            "sql/sources/raw.yml": _FLOAT_ARRAY_SOURCE,
            "python/nodes/loaders/scores/loader.py": _FLOAT_ARRAY_LOADER,
        },
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "load"), project_dir=project_dir
        )

        assert result.returncode == 0, result.stdout + result.stderr
        rows: tuple[tuple[object, ...], ...] = fetch_snowflake_rows(
            schema_name=schema_name,
            sql=(
                "SELECT f.index, TYPEOF(f.value), f.value::FLOAT, TO_JSON(f.value) "
                f"FROM {relation_name(schema_name=schema_name, name='scores')} t, "
                "LATERAL FLATTEN(input => t.scores) f ORDER BY f.index"
            ),
        )
        assert stringify_warehouse_rows(rows) == test_case.expected_rows
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
