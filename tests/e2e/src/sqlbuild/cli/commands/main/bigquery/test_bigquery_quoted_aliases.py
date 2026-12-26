"""BigQuery e2e: a model alias quotes a name in backticks; double quotes are a string, refused."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryQuotedAliasE2ETestCase,
    BigQueryRefusedAliasE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    fetch_bigquery_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    aliased_orders_model,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    build_bigquery_connection_config,
    build_unique_dataset_name,
)

# Hook SQL names the model's table through its context, which keeps the alias's backticks.
_ADD_ONE_CENT_HOOK: str = (
    ", post_hooks [inline_sql('UPDATE @@CTX:destination.qualified "
    "SET amount_cents = amount_cents + 1 WHERE TRUE')]"
)
_ORDER_TOTALS_SQL: str = (
    "MODEL (description 'Each large order.', materialized table);\n\n"
    'SELECT order_id, amount_cents FROM __ref("large_orders")\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryRefusedAliasE2ETestCase(
            description="a double-quoted mixed-case alias",
            alias='"Orders"',
            expected_fragments=(
                "[A017]",
                'alias "Orders" is a string in BigQuery SQL, not a quoted name',
                "write the name bare, Orders, or in backticks, `Orders`",
            ),
        ),
        BigQueryRefusedAliasE2ETestCase(
            description="a double-quoted alias with a space",
            alias='"large orders"',
            expected_fragments=(
                "[A017]",
                'alias "large orders" is a string in BigQuery SQL, not a quoted name',
                "write the name bare, large orders, or in backticks, `large orders`",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_double_quoted_alias_when_compiling_on_bigquery_then_compile_refuses_it(
    tmp_path: Path, test_case: BigQueryRefusedAliasE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_refused_alias")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_refused_alias",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_refused_alias", dataset_name=dataset_name
            ),
            "sql/models/large_orders.sql": aliased_orders_model(alias=test_case.alias, order_id=1),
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
        BigQueryQuotedAliasE2ETestCase(
            description="backticked names build and rebuild, and a hook updates its own table",
            aliases={"large_orders": "`large orders`", "mixed_orders": "`Orders`"},
            expected_tables=(("Orders",), ("large orders",), ("order_totals",)),
            expected_rows={
                "`large orders`": ((1, 104),),
                "`Orders`": ((2, 104),),
                "order_totals": ((1, 104),),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_backticked_aliases_when_building_on_bigquery_then_they_name_their_tables(
    tmp_path: Path, test_case: BigQueryQuotedAliasE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_quoted_alias")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_quoted_alias",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_quoted_alias", dataset_name=dataset_name
            ),
            "sql/models/large_orders.sql": aliased_orders_model(
                alias=test_case.aliases["large_orders"],
                header_extra=_ADD_ONE_CENT_HOOK,
            ),
            "sql/models/mixed_orders.sql": aliased_orders_model(
                alias=test_case.aliases["mixed_orders"], order_id=2
            ),
            "sql/models/order_totals.sql": _ORDER_TOTALS_SQL,
        },
    )
    project_name: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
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
            fetch_bigquery_rows(
                dataset_name=dataset_name,
                sql=(
                    f"SELECT table_name FROM `{project_name}.{dataset_name}.INFORMATION_SCHEMA.TABLES` "
                    "WHERE NOT STARTS_WITH(table_name, '_sqlbuild') ORDER BY table_name"
                ),
            )
            == test_case.expected_tables
        )
        for relation, rows in test_case.expected_rows.items():
            assert (
                fetch_bigquery_rows(
                    dataset_name=dataset_name,
                    sql=f"SELECT * FROM `{project_name}.{dataset_name}`.{relation} ORDER BY 1",
                )
                == rows
            ), relation
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
