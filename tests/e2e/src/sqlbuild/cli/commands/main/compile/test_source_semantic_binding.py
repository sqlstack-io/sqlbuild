"""Warehouse schemas close uncontracted sources before model execution."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    JoinGroupBindingCase,
    SourceSemanticBindingCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    run_sqb,
    table_exists,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SourceSemanticBindingCase(
            description="plan checks inspected source columns", command="plan"
        ),
        SourceSemanticBindingCase(
            description="build checks before executing models", command="build"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_open_source_when_planning_then_live_columns_reject_missing_reference(
    test_case: SourceSemanticBindingCase,
    tmp_path: Path,
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_binding",
        repo_files={
            "sqlbuild_project.toml": 'name = "source_binding"\nadapter = "duckdb"\n[connection]\ndatabase = "orders.duckdb"\n',
            "sql/sources/orders.yml": "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n    table: raw_orders\n",
            "sql/models/orders.sql": 'MODEL (description "Test model orders.", materialized table);\nSELECT missing FROM __source("raw_orders")\n',
        },
    )
    database: Path = project / "orders.duckdb"
    execute_duckdb(db_path=database, sql="CREATE TABLE raw_orders AS SELECT 1 AS id")
    compiled: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project, command=("compile", "--no-cache")
    )
    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    planned: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project, command=(test_case.command,)
    )
    assert planned.returncode != 0
    assert f"error[{test_case.expected_code}]" in planned.stdout + planned.stderr
    assert "sql/models/orders.sql:2:" in planned.stdout + planned.stderr
    assert not table_exists(db_path=database, table_name="orders")


@pytest.mark.parametrize(
    "test_case",
    [
        SourceSemanticBindingCase(
            description="plan stops before connection", command="plan", expected_code="B300"
        ),
        SourceSemanticBindingCase(
            description="build stops before connection", command="build", expected_code="B300"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_metadata_when_planning_then_no_warehouse_connection_is_opened(
    test_case: SourceSemanticBindingCase,
    tmp_path: Path,
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="metadata_binding",
        repo_files={
            "sqlbuild_project.toml": 'name = "metadata_binding"\nadapter = "duckdb"\n[connection]\ndatabase = "orders.duckdb"\n',
            "sql/models/orders.sql": "MODEL (description 'Test model orders.', materialized table, unique_key [missing]);\nSELECT 1 AS id\n",
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project, command=(test_case.command,)
    )
    assert result.returncode != 0
    assert f"error[{test_case.expected_code}]" in result.stdout + result.stderr
    assert not (project / "orders.duckdb").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        JoinGroupBindingCase(
            description="members read inside their aliased group",
            model_sql=(
                'SELECT j.order_id, j.amount FROM (__source("raw_orders") AS o'
                ' JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id) AS j'
            ),
            expected_errors=(),
            expected_built=True,
        ),
        JoinGroupBindingCase(
            description="a second member's column read through the group alias",
            model_sql=(
                'SELECT j.order_id, j.email FROM (__source("raw_orders") AS o'
                ' JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id) AS j'
            ),
            expected_errors=(),
            expected_built=True,
        ),
        JoinGroupBindingCase(
            description="members read inside a nested aliased group",
            model_sql=(
                'SELECT k.order_id, k.amount FROM ((__source("raw_orders") AS o'
                ' JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id) AS j'
                ' JOIN __source("raw_customers") AS d ON j.customer_id = d.customer_id) AS k'
            ),
            expected_errors=(),
            expected_built=True,
        ),
        JoinGroupBindingCase(
            description="member read outside its aliased group",
            model_sql=(
                'SELECT o.order_id, j.amount FROM (__source("raw_orders") AS o'
                ' JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id) AS j'
            ),
            expected_errors=("error[B004]", "Unknown table or alias 'o'"),
            expected_built=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_aliased_join_group_over_open_sources_when_building_then_only_its_members_resolve_inside_it(
    test_case: JoinGroupBindingCase,
    tmp_path: Path,
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="join_group_binding",
        repo_files={
            "sqlbuild_project.toml": 'name = "join_group_binding"\nadapter = "duckdb"\n[connection]\ndatabase = "orders.duckdb"\n',
            "sql/sources/orders.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n    table: raw_orders\n"
                "  - name: raw_customers\n    description: Test source raw_customers.\n    table: raw_customers\n"
            ),
            "sql/models/order_groups.sql": f'MODEL (description "Test model order_groups.", materialized table);\n{test_case.model_sql}\n',
        },
    )
    database: Path = project / "orders.duckdb"
    execute_duckdb(
        db_path=database,
        sql=(
            "CREATE TABLE raw_orders AS SELECT 1 AS order_id, 10 AS customer_id, 25 AS amount;"
            " CREATE TABLE raw_customers AS SELECT 10 AS customer_id, 'a@example.com' AS email"
        ),
    )
    built: subprocess.CompletedProcess[str] = run_sqb(project_dir=project, command=("build",))
    output: str = built.stdout + built.stderr
    assert (built.returncode == 0) == (not test_case.expected_errors), output
    assert all(error in output for error in test_case.expected_errors), output
    assert table_exists(db_path=database, table_name="order_groups") == test_case.expected_built


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
