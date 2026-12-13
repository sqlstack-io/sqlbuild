"""CLI e2e coverage: where a target whose schema names none keeps SQLBuild's own tables, never in a schema named preserve."""

from __future__ import annotations

import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeferClonePlacementRefusalE2ETestCase,
    OwnTablesJanitorE2ETestCase,
    OwnTablesPlanFallbackE2ETestCase,
    OwnTablesPruneE2ETestCase,
    PreservedTargetOwnTablesE2ETestCase,
    PreservedTargetOwnTablesRefusalE2ETestCase,
    SnowflakePreservedTargetRefusalE2ETestCase,
    UnplacedOwnTablesRefusalE2ETestCase,
    UnplacedOwnTablesRunE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    NO_DEFAULT_SCHEMA_ADAPTER,
    duckdb_relations,
    duckdb_schema_names,
    duckdb_table_schemas,
    prepare_preserve_own_tables_project,
    prepare_unplaced_own_tables_project,
    recalled_listing_schemas,
    recalled_statement_text,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_COST_ADAPTER: str = (
    "from decimal import Decimal\n\n"
    "from sqlbuild.adapter.contract.classes.resource_costs import ResourceCostsMixin\n"
    "from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter\n"
    "from sqlbuild.cost.models import RunCostSummary\n"
    "from sqlbuild.cost.types import CostCapability, CostStatus\n\n\n"
    "class DuckDbCostAdapter(ResourceCostsMixin, DuckDbAdapter):\n"
    '    adapter_name = "duckdb_costs"\n\n'
    "    def cost_capability(self):\n"
    "        return CostCapability.SNOWFLAKE_QUERY_HISTORY\n\n"
    "    def collect_run_cost(self, **kwargs):\n"
    "        return RunCostSummary(\n"
    "            status=CostStatus.COMPLETE,\n"
    '            usd_per_credit=kwargs["usd_per_credit"],\n'
    '            rate_source=kwargs["rate_source"],\n'
    "        )\n"
)
_NO_DEFAULT_SCHEMA_COST_ADAPTER: str = (
    _COST_ADAPTER + "\n    def default_schema(self):\n        return None\n"
)
_DIFF_QUERIES: tuple[str, ...] = (
    "--left-query",
    "SELECT order_id, amount_cents FROM marts.orders",
    "--right-query",
    "SELECT order_id, amount_cents + 1 AS amount_cents FROM marts.orders",
    "--key",
    "order_id",
)


@pytest.mark.parametrize(
    "test_case",
    [
        PreservedTargetOwnTablesE2ETestCase(
            description="own tables go to the default schema",
            target_lines='schema = "preserve"\ndefault_schema = "sqlbuild_state"\n',
            adapter_source=_COST_ADAPTER,
            expected_own_schema="sqlbuild_state",
        ),
        PreservedTargetOwnTablesE2ETestCase(
            description="own tables go to the adapter's default schema without a default schema",
            target_lines='schema = "preserve"\n',
            adapter_source=_COST_ADAPTER,
            expected_own_schema="main",
        ),
        PreservedTargetOwnTablesE2ETestCase(
            description="a per-model schema keeps own tables out of the loader schema",
            target_lines='schema = "${CTX:model.schema}"\nloader_schema = "sqlbuild_state"\n',
            adapter_source=_COST_ADAPTER,
            expected_own_schema="main",
        ),
        PreservedTargetOwnTablesE2ETestCase(
            description="a per-model schema without an adapter default uses the default schema",
            target_lines='schema = "${CTX:model.schema}"\ndefault_schema = "sqlbuild_state"\n',
            adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
            expected_own_schema="sqlbuild_state",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_when_building_and_diffing_then_own_tables_avoid_a_preserve_schema(
    tmp_path: Path,
    test_case: PreservedTargetOwnTablesE2ETestCase,
) -> None:
    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines=test_case.target_lines,
        adapter_source=test_case.adapter_source,
    )
    db_path: Path = project_dir / "warehouse.duckdb"

    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    diff: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "diff", *_DIFF_QUERIES), project_dir=project_dir
    )

    assert build.returncode == 0, build.stdout + build.stderr
    assert diff.returncode == 1, diff.stdout + diff.stderr
    assert "order_id=1 | 100 -> 101" in diff.stdout, diff.stdout + diff.stderr
    assert "Query diff immediate cleanup  OK" in diff.stderr, diff.stderr
    assert "preserve" not in duckdb_schema_names(db_path)
    assert duckdb_table_schemas(db_path, "orders") == {"marts"}
    assert duckdb_table_schemas(db_path, "_sqlbuild_resource_costs") == {
        test_case.expected_own_schema
    }
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=f"SELECT COUNT(*) FROM {test_case.expected_own_schema}._sqlbuild_resource_costs",
    )
    assert rows[0][0] > 0


@pytest.mark.parametrize(
    "test_case",
    [
        PreservedTargetOwnTablesRefusalE2ETestCase(
            description="no default schema and no adapter default schema refuses before running",
            target_lines='schema = "preserve"\n',
            adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
            expected_error=(
                "error[S105]: Target 'live' sets schema = 'preserve', so each model keeps its own "
                "schema, and the duckdb_costs adapter has no default schema"
            ),
        ),
        PreservedTargetOwnTablesRefusalE2ETestCase(
            description="a per-model schema without a default or adapter default schema refuses",
            target_lines='schema = "${CTX:model.schema}"\n',
            adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
            expected_error=(
                "error[S105]: Target 'live' sets schema = '${CTX:model.schema}', which each model "
                "resolves for itself, and the duckdb_costs adapter has no default schema"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_without_own_table_schema_when_building_then_s105_refuses_before_running(
    tmp_path: Path,
    test_case: PreservedTargetOwnTablesRefusalE2ETestCase,
) -> None:
    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines=test_case.target_lines,
        adapter_source=test_case.adapter_source,
    )
    db_path: Path = project_dir / "warehouse.duckdb"

    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    diff: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "diff", *_DIFF_QUERIES), project_dir=project_dir
    )
    no_work: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--exclude", "orders"), project_dir=project_dir
    )

    build_output: str = build.stdout + build.stderr
    diff_output: str = diff.stdout + diff.stderr
    assert build.returncode != 0, build_output
    assert test_case.expected_error in build_output, build_output
    assert "resource cost history" in build_output, build_output
    assert not db_path.exists() or not duckdb_table_schemas(db_path, "orders")
    assert diff.returncode != 0, diff_output
    assert test_case.expected_error in diff_output, diff_output
    assert no_work.returncode == 0, no_work.stdout + no_work.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        UnplacedOwnTablesRefusalE2ETestCase(
            description="a build that records audit history",
            command=("build",),
            expected_refused_tables="audit history",
        ),
        UnplacedOwnTablesRefusalE2ETestCase(
            description="a standalone audit",
            command=("audit",),
            expected_refused_tables="audit history",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_without_own_table_schema_when_a_run_writes_own_tables_then_s105_refuses_it(
    tmp_path: Path,
    test_case: UnplacedOwnTablesRefusalE2ETestCase,
) -> None:
    project_dir: Path = prepare_unplaced_own_tables_project(tmp_path=tmp_path)
    db_path: Path = project_dir / "warehouse.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode != 0, output
    assert (
        "error[S105]: Target 'live' sets schema = 'preserve', so each model keeps its own "
        "schema, and the duckdb_costs adapter has no default schema"
    ) in output, output
    assert test_case.expected_refused_tables in output, output
    assert not db_path.exists() or not duckdb_table_schemas(db_path, "_sqlbuild_audit_results")
    assert not db_path.exists() or not duckdb_table_schemas(db_path, "orders")


@pytest.mark.parametrize(
    "test_case",
    [
        UnplacedOwnTablesRunE2ETestCase(
            description="a build without audits",
            command=("build", "--no-audits"),
            expected_exit_code=0,
        ),
        UnplacedOwnTablesRunE2ETestCase(
            description="a seed load",
            command=("seed",),
            expected_exit_code=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_without_own_table_schema_when_a_run_writes_none_of_them_then_it_runs(
    tmp_path: Path,
    test_case: UnplacedOwnTablesRunE2ETestCase,
) -> None:
    project_dir: Path = prepare_unplaced_own_tables_project(tmp_path=tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert "error[S105]" not in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        DeferClonePlacementRefusalE2ETestCase(
            description="a preserve target without a schema for own tables",
            live_target_lines='schema = "preserve"\n',
            adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
            order_totals_header='MODEL (description "Order totals.");',
            expected_error=(
                "error[S105]: Target 'live' sets schema = 'preserve', so each model keeps its own "
                "schema, and the duckdb_costs adapter has no default schema"
            ),
        ),
        DeferClonePlacementRefusalE2ETestCase(
            description="audits without cost history still refuse before cloning",
            live_target_lines='schema = "preserve"\n',
            adapter_source=NO_DEFAULT_SCHEMA_ADAPTER,
            order_totals_header=(
                'MODEL (description "Order totals.",\n'
                "  columns (amount_cents (audits [not_null])),\n);"
            ),
            expected_error="so SQLBuild has no schema for its audit history",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_no_place_for_own_tables_when_building_with_defer_clone_then_s105_refuses_before_cloning(
    tmp_path: Path,
    test_case: DeferClonePlacementRefusalE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="defer_clone_placement",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "defer_clone_placement"\nadapter = "duckdb_costs"\n'
                'default_target = "live"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n\n'
                '[targets.prod]\nschema = "prod"\n\n'
                f"[targets.live]\n{test_case.live_target_lines}\n"
                '[defaults]\nmaterialized = "table"\nschema = "marts"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\nSELECT 1 AS order_id, 100 AS amount_cents\n'
            ),
            "sql/models/order_totals.sql": (
                f"{test_case.order_totals_header}\n\n"
                'SELECT SUM(amount_cents) AS amount_cents FROM __ref("orders")\n'
            ),
            "python/adapters/duckdb_costs.py": test_case.adapter_source,
        },
    )
    db_path: Path = project_dir / "warehouse.duckdb"
    prod: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--target", "prod"), project_dir=project_dir
    )
    assert prod.returncode == 0, prod.stdout + prod.stderr
    relations_before: set[tuple[str, str]] = duckdb_relations(db_path)

    live: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "build",
            "--select",
            "order_totals",
            "--defer-clone-from",
            "prod",
        ),
        project_dir=project_dir,
    )

    output: str = live.stdout + live.stderr
    assert live.returncode != 0, output
    assert test_case.expected_error in output, output
    assert "Prephase  defer clone" not in output, output
    assert duckdb_relations(db_path) == relations_before


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakePreservedTargetRefusalE2ETestCase(
            description="snowflake has no default schema, so a query diff needs a default schema",
            target_lines='database = "ANALYTICS"\nschema = "preserve"\n',
            expected_error=(
                "error[S105]: Target 'prod' sets schema = 'preserve', so each model keeps its own "
                "schema, and the snowflake adapter has no default schema, so SQLBuild has no "
                'schema for its query diff scratch tables. Add default_schema = "..." to '
                "[targets.prod] in sqlbuild_project.toml"
            ),
        ),
        SnowflakePreservedTargetRefusalE2ETestCase(
            description="a per-model snowflake schema needs a default schema for a query diff",
            target_lines='database = "ANALYTICS"\nschema = "${CTX:model.schema}"\n',
            expected_error=(
                "error[S105]: Target 'prod' sets schema = '${CTX:model.schema}', which each model "
                "resolves for itself, and the snowflake adapter has no default schema, so SQLBuild "
                "has no schema for its query diff scratch tables."
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_preserve_target_without_default_schema_when_diffing_then_s105_names_the_fix(
    tmp_path: Path,
    test_case: SnowflakePreservedTargetRefusalE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_preserve",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "snowflake_preserve"\nadapter = "snowflake"\ndefault_target = "prod"\n\n'
                '[connection]\naccount = "example-account"\nuser = "builder"\n'
                'password = "unused"\nwarehouse = "TRANSFORM_WH"\n\n'
                f"[targets.prod]\n{test_case.target_lines}"
            ),
        },
    )

    diff: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "diff", *_DIFF_QUERIES), project_dir=project_dir
    )

    output: str = diff.stdout + diff.stderr
    assert diff.returncode == 3, output
    assert test_case.expected_error in output, output
    assert "Query diff connection" not in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        OwnTablesJanitorE2ETestCase(
            description="preserve schema",
            target_lines='schema = "preserve"\ndefault_schema = "sqlbuild_state"\n',
            expected_schemas_scanned=2,
        ),
        OwnTablesJanitorE2ETestCase(
            description="per-model schema",
            target_lines='schema = "${CTX:model.schema}"\ndefault_schema = "sqlbuild_state"\n',
            expected_schemas_scanned=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_own_tables_in_the_default_schema_when_running_the_janitor_then_it_scans_that_schema(
    tmp_path: Path, test_case: OwnTablesJanitorE2ETestCase
) -> None:
    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines=test_case.target_lines + "\n[janitor]\nenabled = true\n",
        adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
    )

    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    janitor: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "janitor", "--auto-approve", "--verbose"),
        project_dir=project_dir,
    )

    assert build.returncode == 0, build.stdout + build.stderr
    assert janitor.returncode == 0, janitor.stdout + janitor.stderr
    scanned: str = rf"schemas scanned\s+{test_case.expected_schemas_scanned}\n"
    assert re.search(scanned, janitor.stdout), janitor.stdout + janitor.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        OwnTablesPruneE2ETestCase(
            description="an older observation of the run is pruned from the default schema",
            target_lines=(
                'schema = "preserve"\ndefault_schema = "sqlbuild_state"\n'
                "\n[janitor]\nenabled = true\ndirect_state_history_versions = 1\n"
            ),
            older_observations_sql=(
                "INSERT INTO sqlbuild_state._sqlbuild_resource_costs "
                "SELECT * REPLACE ('older-' || observation_id AS observation_id, "
                "observed_at - INTERVAL 1 HOUR AS observed_at) "
                "FROM sqlbuild_state._sqlbuild_resource_costs"
            ),
            expected_observations=1,
        ),
        OwnTablesPruneE2ETestCase(
            description="a project left without models still prunes the default schema",
            target_lines=(
                'schema = "preserve"\ndefault_schema = "sqlbuild_state"\n'
                "\n[janitor]\nenabled = true\ndirect_state_history_versions = 1\n"
            ),
            older_observations_sql=(
                "INSERT INTO sqlbuild_state._sqlbuild_resource_costs "
                "SELECT * REPLACE ('older-' || observation_id AS observation_id, "
                "observed_at - INTERVAL 1 HOUR AS observed_at) "
                "FROM sqlbuild_state._sqlbuild_resource_costs"
            ),
            expected_observations=1,
            removed_after_build="sql/models",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cost_history_in_the_default_schema_when_running_the_janitor_then_it_prunes_there(
    tmp_path: Path, test_case: OwnTablesPruneE2ETestCase
) -> None:
    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines=test_case.target_lines,
        adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
    )
    warehouse: Path = project_dir / "warehouse.duckdb"

    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    shutil.rmtree(project_dir / test_case.removed_after_build, ignore_errors=True)
    execute_duckdb(db_path=warehouse, sql=test_case.older_observations_sql)
    before: list[tuple[Any, ...]] = query_duckdb(
        db_path=warehouse, sql="SELECT count(*) FROM sqlbuild_state._sqlbuild_resource_costs"
    )
    janitor: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "janitor", "--auto-approve"), project_dir=project_dir
    )
    after: list[tuple[Any, ...]] = query_duckdb(
        db_path=warehouse,
        sql="SELECT count(*), count(*) FILTER (WHERE observation_id LIKE 'older-%') "
        "FROM sqlbuild_state._sqlbuild_resource_costs",
    )

    assert build.returncode == 0, build.stdout + build.stderr
    assert before == [(2 * test_case.expected_observations,)]
    assert janitor.returncode == 0, janitor.stdout + janitor.stderr
    assert after == [(test_case.expected_observations, 0)], janitor.stdout + janitor.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        OwnTablesPlanFallbackE2ETestCase(
            description="a source-only plan reads state from the default schema",
            target_lines='schema = "preserve"\ndefault_schema = "sqlbuild_state"\n',
            selection="source:raw_orders",
            expected_listed_schemas=frozenset({"main", "sqlbuild_state"}),
        ),
        OwnTablesPlanFallbackE2ETestCase(
            description="a source-only plan under a per-model schema without a place reads no state",
            target_lines='schema = "dev_${CTX:model.schema}"\n',
            selection="source:raw_orders",
            expected_listed_schemas=frozenset({"main"}),
        ),
        OwnTablesPlanFallbackE2ETestCase(
            description="a source-only plan under a per-model schema reads state from the default schema",
            target_lines='schema = "dev_${CTX:model.schema}"\ndefault_schema = "sqlbuild_state"\n',
            selection="source:raw_orders",
            expected_listed_schemas=frozenset({"main", "sqlbuild_state"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_when_planning_no_model_then_state_is_never_read_from_preserve(
    tmp_path: Path, test_case: OwnTablesPlanFallbackE2ETestCase
) -> None:
    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines=test_case.target_lines,
        adapter_source=_NO_DEFAULT_SCHEMA_COST_ADAPTER,
    )
    (project_dir / "sql" / "sources").mkdir(parents=True)
    (project_dir / "sql" / "sources" / "raw.yml").write_text(
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
        "    schema: main\n    table: raw_orders\n"
    )

    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--select", test_case.selection), project_dir=project_dir
    )

    assert plan.returncode == 0, plan.stdout + plan.stderr
    assert recalled_listing_schemas(project_dir=project_dir) == test_case.expected_listed_schemas
    statements: str = recalled_statement_text(project_dir=project_dir)
    assert "'preserve'" not in statements
    assert "${CTX:" not in statements
