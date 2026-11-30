"""CLI e2e coverage: where a `preserve` target keeps SQLBuild's own tables, never in a schema named preserve."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    PreservedTargetOwnTablesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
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
_NO_DEFAULT_SCHEMA: str = "\n    def default_schema(self):\n        return None\n"
_DIFF_QUERIES: tuple[str, ...] = (
    "--left-query",
    "SELECT order_id, amount_cents FROM marts.orders",
    "--right-query",
    "SELECT order_id, amount_cents + 1 AS amount_cents FROM marts.orders",
    "--key",
    "order_id",
)


def _preserve_project(tmp_path: Path, test_case: PreservedTargetOwnTablesE2ETestCase) -> Path:
    adapter: str = _COST_ADAPTER + (
        "" if test_case.adapter_has_default_schema else _NO_DEFAULT_SCHEMA
    )
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="preserve_own_tables",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "preserve_own_tables"\nadapter = "duckdb_costs"\ndefault_target = "live"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n\n'
                f"[targets.live]\n{test_case.target_lines}\n"
                '[defaults]\nmaterialized = "table"\nschema = "marts"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\n'
                "SELECT 1 AS order_id, 100 AS amount_cents\n"
                "UNION ALL\nSELECT 2 AS order_id, 200 AS amount_cents\n"
            ),
            "python/adapters/duckdb_costs.py": adapter,
        },
    )


def _schemas(db_path: Path) -> set[str]:
    rows = query_duckdb(db_path=db_path, sql="SELECT schema_name FROM information_schema.schemata")
    return {str(row[0]) for row in rows}


def _tables(db_path: Path, name: str) -> set[str]:
    rows = query_duckdb(
        db_path=db_path,
        sql=f"SELECT table_schema FROM information_schema.tables WHERE table_name = '{name}'",
    )
    return {str(row[0]) for row in rows}


@pytest.mark.parametrize(
    "test_case",
    [
        PreservedTargetOwnTablesE2ETestCase(
            description="own tables go to the loader schema",
            target_lines='schema = "preserve"\nloader_schema = "sqlbuild_state"\n',
            adapter_has_default_schema=True,
            expected_own_schema="sqlbuild_state",
        ),
        PreservedTargetOwnTablesE2ETestCase(
            description="own tables go to the adapter's default schema without a loader schema",
            target_lines='schema = "preserve"\n',
            adapter_has_default_schema=True,
            expected_own_schema="main",
        ),
        PreservedTargetOwnTablesE2ETestCase(
            description="no loader schema and no adapter default schema refuses before running",
            target_lines='schema = "preserve"\n',
            adapter_has_default_schema=False,
            expected_own_schema=None,
            expected_error=(
                "error[S105]: Target 'live' sets schema = 'preserve', so each model keeps its own "
                "schema, and the duckdb_costs adapter has no default schema"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_when_building_and_diffing_then_own_tables_avoid_a_preserve_schema(
    tmp_path: Path,
    test_case: PreservedTargetOwnTablesE2ETestCase,
) -> None:
    project_dir: Path = _preserve_project(tmp_path, test_case)
    db_path: Path = project_dir / "warehouse.duckdb"

    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    diff: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "diff", *_DIFF_QUERIES), project_dir=project_dir
    )

    if test_case.expected_own_schema is None:
        assert build.returncode != 0, build.stdout + build.stderr
        assert test_case.expected_error in build.stdout + build.stderr, build.stdout + build.stderr
        assert "resource cost history" in build.stdout + build.stderr
        assert not db_path.exists() or not _tables(db_path, "orders")
        assert diff.returncode != 0, diff.stdout + diff.stderr
        assert test_case.expected_error in diff.stdout + diff.stderr, diff.stdout + diff.stderr
        no_work: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--exclude", "orders"), project_dir=project_dir
        )
        assert no_work.returncode == 0, no_work.stdout + no_work.stderr
        return
    assert build.returncode == 0, build.stdout + build.stderr
    assert diff.returncode == 1, diff.stdout + diff.stderr
    assert "order_id=1 | 100 -> 101" in diff.stdout, diff.stdout + diff.stderr
    assert "Query diff immediate cleanup  OK" in diff.stderr, diff.stderr
    assert "preserve" not in _schemas(db_path)
    assert _tables(db_path, "orders") == {"marts"}
    assert _tables(db_path, "_sqlbuild_resource_costs") == {test_case.expected_own_schema}
    rows = query_duckdb(
        db_path=db_path,
        sql=f"SELECT COUNT(*) FROM {test_case.expected_own_schema}._sqlbuild_resource_costs",
    )
    assert rows[0][0] > 0


def test_given_snowflake_preserve_target_without_loader_schema_when_diffing_then_s105_names_the_fix(
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_preserve",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "snowflake_preserve"\nadapter = "snowflake"\ndefault_target = "prod"\n\n'
                '[connection]\naccount = "example-account"\nuser = "builder"\n'
                'password = "unused"\nwarehouse = "TRANSFORM_WH"\n\n'
                '[targets.prod]\ndatabase = "ANALYTICS"\nschema = "preserve"\n'
            ),
        },
    )

    diff: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "diff", *_DIFF_QUERIES), project_dir=project_dir
    )

    output: str = diff.stdout + diff.stderr
    assert diff.returncode == 3, output
    assert (
        "error[S105]: Target 'prod' sets schema = 'preserve', so each model keeps its own schema, "
        "and the snowflake adapter has no default schema, so SQLBuild has no schema for its query "
        'diff scratch tables. Add loader_schema = "..." to [targets.prod] in sqlbuild_project.toml'
    ) in output, output
    assert "Query diff connection" not in output, output
