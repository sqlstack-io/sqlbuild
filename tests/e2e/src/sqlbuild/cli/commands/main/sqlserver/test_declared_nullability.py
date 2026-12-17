"""SQL Server E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    DeclaredNullabilityTestCase,
    SqlServerDeclaredColumnTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    prepare_inline_project,
    run_declared_nullability_builds,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_sqlserver_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    project_toml: str = build_sqlserver_project_toml(
        project_name="declared_nullability", schema_name=schema, config=config
    )
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized=test_case.materialized,
            contract=test_case.contract,
            builds=test_case.builds,
            project_toml=project_toml,
            types={"int": "INT", "big": "BIGINT", "text": "NVARCHAR"},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[str, bool], ...] = tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_sqlserver_rows(
                sql="SELECT name, is_nullable FROM sys.columns "
                f"WHERE object_id = OBJECT_ID(N'[{schema}].[orders]') ORDER BY name",
                config=config,
            )
        )

        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert all(fragment in output for fragment in test_case.expected_fragments), output
        assert stored == test_case.expected_nullable, output
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerDeclaredColumnTestCase(
            description="a declared nullable column keeps its collation",
            columns='code (description "Code.")',
            select="code",
            expected_columns=(("code", True, "Latin1_General_CS_AS", False),),
        ),
        SqlServerDeclaredColumnTestCase(
            description="a passed-through identity column builds and stays NOT NULL",
            columns='id (description "Id."), code (description "Code.")',
            select="id, code",
            expected_columns=(
                ("code", True, "Latin1_General_CS_AS", False),
                ("id", False, None, True),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_source_column_properties_when_declared_nullable_on_sqlserver_then_they_are_kept(
    test_case: SqlServerDeclaredColumnTestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="declared_columns")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    execute_sqlserver_sql(
        sql=f"CREATE TABLE [{schema}].[raw_orders] (id INT IDENTITY(1,1) NOT NULL, "
        "code NVARCHAR(20) COLLATE Latin1_General_CS_AS NOT NULL); "
        f"INSERT INTO [{schema}].[raw_orders] (code) VALUES (N'Ab')",
        config=config,
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"),
            project_dir=prepare_inline_project(
                tmp_path=tmp_path,
                project_name="declared_columns",
                repo_files={
                    "sqlbuild_project.toml": build_sqlserver_project_toml(
                        project_name="declared_columns", schema_name=schema, config=config
                    ),
                    "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n"
                    f"    description: Orders.\n    schema: {schema}\n    table: raw_orders\n",
                    "sql/models/orders.sql": 'MODEL (description "Orders.", materialized table, '
                    f"columns ({test_case.columns}));\n\n"
                    f'SELECT {test_case.select} FROM __source("raw_orders")\n',
                },
            ),
        )
        stored: tuple[tuple[object, ...], ...] = tuple(
            (str(row[0]), bool(row[1]), row[2], bool(row[3]))
            for row in fetch_sqlserver_rows(
                sql="SELECT name, is_nullable, collation_name, is_identity FROM sys.columns "
                f"WHERE object_id = OBJECT_ID(N'[{schema}].[orders]') ORDER BY name",
                config=config,
            )
        )

        assert result.returncode == 0, result.stdout + result.stderr
        assert stored == test_case.expected_columns, result.stdout + result.stderr
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
