"""Databricks e2e: a model alias quotes a name in backticks; double quotes and names Unity Catalog cannot hold are refused."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.databricks._test_types import (
    DatabricksQuotedAliasE2ETestCase,
    DatabricksRefusedAliasE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.databricks.helpers import (
    build_databricks_project_toml,
    cleanup_databricks_schema,
    fetch_databricks_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    aliased_orders_model,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.databricks.helpers import (
    build_databricks_connection_config,
    build_unique_schema_name,
)

_ORDER_TOTALS_SQL: str = (
    "MODEL (description 'Each order.', materialized table);\n\n"
    'SELECT order_id, amount_cents FROM __ref("large_orders")\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksRefusedAliasE2ETestCase(
            description="a double-quoted alias names the table an earlier build made",
            alias='"Orders"',
            expected_fragments=(
                "[A017]",
                'alias "Orders" is a string in Databricks SQL, not a quoted name',
                "write the name bare, Orders, or in backticks, `Orders`",
                'a build with this alias created a table named "orders", quote characters '
                "included, which SQLBuild no longer manages: rename or drop it yourself",
            ),
        ),
        DatabricksRefusedAliasE2ETestCase(
            description="a double-quoted alias with a space",
            alias='"large orders"',
            expected_fragments=(
                "[A017]",
                'alias "large orders" is a string in Databricks SQL, not a quoted name',
            ),
        ),
        DatabricksRefusedAliasE2ETestCase(
            description="a backticked name with a space Unity Catalog cannot hold",
            alias="`large orders`",
            expected_fragments=(
                "[A017]",
                "names a table Unity Catalog cannot hold: names cannot contain spaces, periods, "
                "forward slashes, or control characters",
                "choose a name without them, such as large_orders",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_alias_databricks_cannot_hold_when_compiling_then_compile_refuses_it(
    tmp_path: Path, test_case: DatabricksRefusedAliasE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_refused_alias")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="databricks_refused_alias",
        repo_files={
            "sqlbuild_project.toml": build_databricks_project_toml(
                project_name="databricks_refused_alias", schema_name=schema_name
            ),
            "sql/models/large_orders.sql": aliased_orders_model(alias=test_case.alias),
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    for fragment in test_case.expected_fragments:
        assert fragment in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksQuotedAliasE2ETestCase(
            description="a backticked mixed-case name builds, rebuilds and refreshes",
            aliases={"large_orders": "`Orders`"},
            expected_tables=(("order_totals",), ("orders",)),
            expected_rows={"`Orders`": ((1, 103),), "order_totals": ((1, 103),)},
        ),
        DatabricksQuotedAliasE2ETestCase(
            description="a bare mixed-case name is found as the lower-case table it names",
            aliases={"large_orders": "Orders"},
            expected_tables=(("order_totals",), ("orders",)),
            expected_rows={"Orders": ((1, 103),), "order_totals": ((1, 103),)},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_mixed_case_alias_when_building_on_databricks_then_it_names_its_table(
    tmp_path: Path, test_case: DatabricksQuotedAliasE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_quoted_alias")
    catalog: str = str(build_databricks_connection_config(schema=schema_name)["catalog"])
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="databricks_quoted_alias",
        repo_files={
            "sqlbuild_project.toml": build_databricks_project_toml(
                project_name="databricks_quoted_alias", schema_name=schema_name
            ),
            "sql/models/large_orders.sql": aliased_orders_model(
                alias=test_case.aliases["large_orders"]
            ),
            "sql/models/order_totals.sql": _ORDER_TOTALS_SQL,
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("plan", "--json"), project_dir=project_dir
        )
        refreshed: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )

        assert first.returncode == 0, first.stdout + first.stderr
        assert plan.returncode == 0, plan.stdout + plan.stderr
        assert refreshed.returncode == 0, refreshed.stdout + refreshed.stderr
        assert {
            model["name"]: model["reason"] for model in json.loads(plan.stdout)["models"]
        } == dict.fromkeys(test_case.aliases.keys() | {"order_totals"}, "no_change")
        assert (
            fetch_databricks_rows(
                schema_name=schema_name,
                sql=(
                    f"SELECT table_name FROM `{catalog}`.information_schema.tables "
                    f"WHERE table_schema = '{schema_name}' "
                    "AND NOT startswith(table_name, '_sqlbuild') ORDER BY table_name"
                ),
            )
            == test_case.expected_tables
        )
        for relation, rows in test_case.expected_rows.items():
            assert (
                fetch_databricks_rows(
                    schema_name=schema_name,
                    sql=f"SELECT * FROM `{catalog}`.`{schema_name}`.{relation} ORDER BY 1",
                )
                == rows
            ), relation
    finally:
        cleanup_databricks_schema(schema_name=schema_name)
