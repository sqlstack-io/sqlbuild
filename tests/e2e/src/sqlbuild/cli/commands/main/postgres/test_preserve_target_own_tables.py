"""Postgres e2e coverage: a `preserve` target keeps SQLBuild's own tables out of a schema named preserve."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresPreservedOwnTablesE2ETestCase,
    PostgresPreservedOwnTablesPruneE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
    postgres_table_schemas,
    prepare_postgres_preserve_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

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


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresPreservedOwnTablesE2ETestCase(
            description="own tables and diff scratch tables go to the default schema",
            loader_line_template='default_schema = "{state_schema}"\n',
            expected_own_schema_template="{state_schema}",
        ),
        PostgresPreservedOwnTablesE2ETestCase(
            description="own tables and diff scratch tables go to public without a default schema",
            loader_line_template="",
            expected_own_schema_template="public",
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
    expected_own_schema: str = test_case.expected_own_schema_template.format(
        state_schema=state_schema
    )
    loader_line: str = test_case.loader_line_template.format(state_schema=state_schema)
    config: dict[str, object] = postgres_e2e_config
    project_dir: Path = prepare_postgres_preserve_project(
        tmp_path=tmp_path,
        config=config,
        target_lines=loader_line,
        model_schema=model_schema,
        adapter_source=_COST_ADAPTER,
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
        assert postgres_table_schemas(name="_sqlbuild_resource_costs", config=config) == {
            expected_own_schema
        }
    finally:
        execute_postgres_sql(
            sql="DROP TABLE IF EXISTS public._sqlbuild_resource_costs", config=config
        )
        cleanup_postgres_schema(schema_name=model_schema, config=config)
        cleanup_postgres_schema(schema_name=state_schema, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresPreservedOwnTablesPruneE2ETestCase(
            description="an older observation of the run is pruned from the default schema",
            target_lines_template=(
                'default_schema = "{state_schema}"\n'
                "\n[janitor]\nenabled = true\ndirect_state_history_versions = 1\n"
            ),
            older_observation_sql_template=(
                "INSERT INTO {state_schema}._sqlbuild_resource_costs "
                "SELECT * FROM {state_schema}._sqlbuild_resource_costs; "
                "UPDATE {state_schema}._sqlbuild_resource_costs "
                "SET observation_id = 'older-' || observation_id, "
                "observed_at = observed_at - interval '1 hour' "
                "WHERE ctid = (SELECT min(ctid) FROM {state_schema}._sqlbuild_resource_costs)"
            ),
            expected_observations=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cost_history_in_the_default_schema_when_running_the_janitor_on_postgres_then_it_prunes_there(
    tmp_path: Path,
    test_case: PostgresPreservedOwnTablesPruneE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    model_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_models")
    state_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_state")
    config: dict[str, object] = postgres_e2e_config
    project_dir: Path = prepare_postgres_preserve_project(
        tmp_path=tmp_path,
        config=config,
        target_lines=test_case.target_lines_template.format(state_schema=state_schema),
        model_schema=model_schema,
        adapter_source=_COST_ADAPTER,
    )
    count_sql: str = (
        "SELECT count(*), count(*) FILTER (WHERE observation_id LIKE 'older-%') "
        f"FROM {state_schema}._sqlbuild_resource_costs"
    )

    try:
        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_postgres_sql(
            sql=test_case.older_observation_sql_template.format(state_schema=state_schema),
            config=config,
        )
        before: tuple[tuple[object, ...], ...] = fetch_postgres_rows(sql=count_sql, config=config)
        janitor: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "janitor", "--auto-approve"), project_dir=project_dir
        )
        after: tuple[tuple[object, ...], ...] = fetch_postgres_rows(sql=count_sql, config=config)

        assert build.returncode == 0, build.stdout + build.stderr
        assert before == ((2 * test_case.expected_observations, 1),)
        assert janitor.returncode == 0, janitor.stdout + janitor.stderr
        assert after == ((test_case.expected_observations, 0),), janitor.stdout + janitor.stderr
    finally:
        cleanup_postgres_schema(schema_name=model_schema, config=config)
        cleanup_postgres_schema(schema_name=state_schema, config=config)
