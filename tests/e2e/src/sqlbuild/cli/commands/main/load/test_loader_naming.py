"""`@loader` names the columns it loads in snake_case unless it sets `naming = "source"`."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.load._test_types import (
    LoaderNamingE2ETestCase,
    LoaderTableNamingE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.load.helpers import (
    build_schema_behavior_project_files,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderNamingE2ETestCase(
            description="a column yielded as x_P lands in the existing X_P with its declared type",
            options="write_strategy='append'",
            columns=(("reading_id", "BIGINT"), ("x_p", "DOUBLE")),
            rows="[{'reading_id': 1, 'x_P': 2}]",
            setup="CREATE TABLE raw_metrics (reading_id BIGINT, X_P DOUBLE)",
            expected_columns=(("reading_id", "BIGINT"), ("X_P", "DOUBLE")),
            expected_rows=((1, 2.0),),
        ),
        LoaderNamingE2ETestCase(
            description="a new table loads x_P as x_p with its declared type",
            options="write_strategy='replace'",
            columns=(("reading_id", "BIGINT"), ("x_p", "DOUBLE")),
            rows="[{'reading_id': 1, 'x_P': 2}]",
            setup="SELECT 1",
            expected_columns=(("reading_id", "BIGINT"), ("x_p", "DOUBLE")),
            expected_rows=((1, 2.0),),
        ),
        LoaderNamingE2ETestCase(
            description="naming='source' keeps the name x_P as the loader yields it",
            options="write_strategy='replace', naming='source'",
            columns=(("reading_id", "BIGINT"),),
            rows="[{'reading_id': 1, 'x_P': 2}]",
            setup="SELECT 1",
            expected_columns=(("reading_id", "BIGINT"), ("x_P", "BIGINT")),
            expected_rows=((1, 2),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_yielding_a_mixed_case_column_when_loading_then_its_naming_decides_the_column(
    tmp_path: Path, test_case: LoaderNamingE2ETestCase
) -> None:
    declared: str = "".join(
        f"      - name: {name}\n        type: {column_type}\n"
        for name, column_type in test_case.columns
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=build_schema_behavior_project_files(
            source_yaml=(
                "sources:\n"
                "  - name: raw_metrics\n"
                "    description: Metric readings.\n"
                "    managed: true\n"
                "    columns:\n" + declared
            ),
            node_files=node_module_files(
                "python/nodes/loaders/raw_metrics.py",
                "from sqlbuild.loaders import loader\n\n"
                f"@loader({test_case.options})\n"
                "def raw_metrics(ctx):\n"
                "    '''Test loader raw_metrics.'''\n"
                f"    return {test_case.rows}\n",
            ),
        ),
    )
    database: Path = project_dir / "source_loader_schema_behavior.duckdb"
    execute_duckdb(db_path=database, sql=test_case.setup)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", "--select", "raw_metrics"), project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    columns: list[tuple[object, ...]] = query_duckdb(
        db_path=database,
        sql=(
            "SELECT column_name, data_type FROM information_schema.columns "
            "WHERE table_name = 'raw_metrics' AND NOT starts_with(column_name, '_sqlload_') "
            "ORDER BY ordinal_position"
        ),
    )
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=database,
        sql=(
            "SELECT * EXCLUDE (_sqlload_load_id, _sqlload_loaded_at) FROM raw_metrics "
            "ORDER BY reading_id"
        ),
    )
    assert tuple(columns) == test_case.expected_columns
    assert tuple(rows) == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderTableNamingE2ETestCase(
            description="a table name snake_case loads under another name stops compile",
            options="write_strategy='replace'",
            table="RawMetrics",
            expected_return_code=1,
            expected_fragment=(
                "source 'raw_metrics' names its table RawMetrics, which the @loader's snake_case "
                "naming loads as raw_metrics, another table in DuckDB; set `table: raw_metrics` "
                'in its sources file, or set naming="source" on the @loader'
            ),
            expected_tables=(),
        ),
        LoaderTableNamingE2ETestCase(
            description="naming='source' loads the table the source names",
            options="write_strategy='replace', naming='source'",
            table="RawMetrics",
            expected_return_code=0,
            expected_fragment="PASS=1",
            expected_tables=("rawmetrics",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_source_table_name_when_loading_then_snake_case_refuses_one_it_would_rename(
    tmp_path: Path, test_case: LoaderTableNamingE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_loader_schema_behavior",
        repo_files=build_schema_behavior_project_files(
            source_yaml=(
                "sources:\n"
                "  - name: raw_metrics\n"
                "    description: Metric readings.\n"
                "    managed: true\n"
                f"    table: {test_case.table}\n"
            ),
            node_files=node_module_files(
                "python/nodes/loaders/raw_metrics.py",
                "from sqlbuild.loaders import loader\n\n"
                f"@loader({test_case.options})\n"
                "def raw_metrics(ctx):\n"
                "    '''Test loader raw_metrics.'''\n"
                "    return [{'reading_id': 1}]\n",
            ),
        ),
    )

    database: Path = project_dir / "source_loader_schema_behavior.duckdb"
    execute_duckdb(db_path=database, sql="SELECT 1")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", "--select", "raw_metrics"), project_dir=project_dir
    )

    output: str = " ".join((result.stdout + result.stderr).split())
    assert result.returncode == test_case.expected_return_code, output
    assert test_case.expected_fragment in output
    tables: tuple[str, ...] = tuple(
        str(row[0])
        for row in query_duckdb(
            db_path=database,
            sql=(
                "SELECT table_name FROM information_schema.tables "
                "WHERE NOT starts_with(table_name, '_sqlbuild_') ORDER BY table_name"
            ),
        )
    )
    assert tables == test_case.expected_tables


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
