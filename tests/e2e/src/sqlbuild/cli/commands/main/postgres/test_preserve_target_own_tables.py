"""Postgres e2e coverage: a `preserve` target keeps SQLBuild's own tables out of a schema named preserve."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresPreservedOwnTablesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_COST_ADAPTER: str = (
    "from sqlbuild.adapter.contract.classes.resource_costs import ResourceCostsMixin\n"
    "from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter\n"
    "from sqlbuild.cost.models import RunCostSummary\n"
    "from sqlbuild.cost.types import CostCapability, CostStatus\n\n\n"
    "class PostgresCostAdapter(ResourceCostsMixin, PostgresAdapter):\n"
    '    adapter_name = "postgres_costs"\n\n'
    "    def cost_capability(self):\n"
    "        return CostCapability.SNOWFLAKE_QUERY_HISTORY\n\n"
    "    def collect_run_cost(self, **kwargs):\n"
    "        return RunCostSummary(\n"
    "            status=CostStatus.COMPLETE,\n"
    '            usd_per_credit=kwargs["usd_per_credit"],\n'
    '            rate_source=kwargs["rate_source"],\n'
    "        )\n"
)


def _own_table_schemas(config: dict[str, object]) -> set[str]:
    rows = fetch_postgres_rows(
        sql=(
            "SELECT table_schema FROM information_schema.tables "
            "WHERE table_name = '_sqlbuild_resource_costs'"
        ),
        config=config,
    )
    return {str(row[0]) for row in rows}


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresPreservedOwnTablesE2ETestCase(
            description="own tables and diff scratch tables go to the loader schema",
            loader_schema=True,
            expected_own_schema=None,
        ),
        PostgresPreservedOwnTablesE2ETestCase(
            description="own tables and diff scratch tables go to public without a loader schema",
            loader_schema=False,
            expected_own_schema="public",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_when_building_and_diffing_on_postgres_then_no_preserve_schema(
    tmp_path: Path,
    test_case: PostgresPreservedOwnTablesE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    model_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_models")
    state_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_state")
    expected_own_schema: str = test_case.expected_own_schema or state_schema
    loader_line: str = f'loader_schema = "{state_schema}"\n' if test_case.loader_schema else ""
    config: dict[str, object] = postgres_e2e_config
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="postgres_preserve_own_tables",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "postgres_preserve_own_tables"\nadapter = "postgres_costs"\n'
                'default_target = "live"\n\n[connection]\n'
                f'host = "{config["host"]}"\nport = {config["port"]}\n'
                f'dbname = "{config["dbname"]}"\nuser = "{config["user"]}"\n'
                f'password = "{config["password"]}"\n\n'
                f'[targets.live]\nschema = "preserve"\n{loader_line}\n'
                f'[defaults]\nmaterialized = "table"\nschema = "{model_schema}"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\n'
                "SELECT 1 AS order_id, 100 AS amount_cents\n"
                "UNION ALL\nSELECT 2 AS order_id, 200 AS amount_cents\n"
            ),
            "python/adapters/postgres_costs.py": _COST_ADAPTER,
        },
    )

    try:
        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        diff: subprocess.CompletedProcess[str] = run_sqb(
            command=(
                "--no-color",
                "diff",
                "--left-query",
                f"SELECT order_id, amount_cents FROM {model_schema}.orders",
                "--right-query",
                f"SELECT order_id, amount_cents + 1 AS amount_cents FROM {model_schema}.orders",
                "--key",
                "order_id",
            ),
            project_dir=project_dir,
        )

        assert build.returncode == 0, build.stdout + build.stderr
        assert f"Query diff materialization  OK  ({expected_own_schema};" in diff.stderr, (
            diff.stdout + diff.stderr
        )
        assert "Query diff immediate cleanup  OK  (2 removed" in diff.stderr, diff.stderr
        assert not fetch_postgres_rows(
            sql="SELECT 1 FROM information_schema.schemata WHERE schema_name = 'preserve'",
            config=config,
        )
        assert _own_table_schemas(config) == {expected_own_schema}
    finally:
        execute_postgres_sql(
            sql="DROP TABLE IF EXISTS public._sqlbuild_resource_costs", config=config
        )
        cleanup_postgres_schema(schema_name=model_schema, config=config)
        cleanup_postgres_schema(schema_name=state_schema, config=config)
