"""E2E tests for sqb build command."""

from __future__ import annotations

import base64
import json
import os
import subprocess
from collections import defaultdict
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    BuildE2ETestCase,
    CtxTargetSchemaE2ETestCase,
    DeferCloneBuildE2ETestCase,
    DirectChangesOnlyBuildE2ETestCase,
    DirectPythonBuildHardeningE2ETestCase,
    MessagelessLoadFailureE2ETestCase,
    PythonBuildE2ETestCase,
    PythonLoaderPersistedResultBuildE2ETestCase,
    PythonLoaderStatusResultBuildE2ETestCase,
    PythonPersistedResultBuildE2ETestCase,
    PythonTargetConfigBuildE2ETestCase,
    PythonTargetIsolationBuildE2ETestCase,
    SelectionAwareStalenessBuildE2ETestCase,
    SlowSessionCloseE2ETestCase,
    UnresolvedTargetSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    assert_defer_clone_build_case,
    build_freshness_error_branch_source_yml,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    prepare_waffle_shop,
    query_duckdb,
    run_sqb,
    table_exists,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_TARGET_CONFIG_RECORDER: str = (
    "import dataclasses, json\n"
    "from pathlib import Path\n\n"
    "def record(ctx, node):\n"
    "    line = {'node': node, **dataclasses.asdict(ctx.target_config)}\n"
    "    with Path(__file__).parents[2].joinpath('target_config.jsonl').open('a') as out:\n"
    "        out.write(json.dumps(line) + '\\n')\n"
)
_TARGET_PROBE_SINK: str = (
    "from python.providers.target_probe import TargetProbe\n"
    "from sqlbuild.event_sinks import LifecycleEvent, lifecycle_event_sink\n\n"
    "@lifecycle_event_sink\n"
    "def probe_events(event: LifecycleEvent, target_probe: TargetProbe) -> None:\n"
    "    del event, target_probe\n"
)
_LOAD_RAISES_WITHOUT_MESSAGE: str = """
import sqlbuild.executor.build._helpers.load_node as load_node


def _raised(**arguments):
    raise {raised}


load_node.run_load = _raised
"""
# A load session's close that is still running, the GIL released, when the interpreter starts
# finalizing (as a warehouse close still waiting on the network is), or for 3 seconds.
_SLOW_SESSION_CLOSE: str = """
import sys
import time

from sqlbuild.executor.load_sessions.classes.load_session import LoadSession

_close = LoadSession.close


def _slow_close(self):
    deadline = time.monotonic() + 3
    while not sys.is_finalizing() and time.monotonic() < deadline:
        time.sleep(0.001)
    _close(self)


LoadSession.close = _slow_close
"""


@pytest.mark.parametrize(
    "test_case",
    [
        DeferCloneBuildE2ETestCase(
            description="selected downstream clones missing upstream boundary from prod",
            project_name="defer_clone_build",
            initial_upstream_sql=(
                "MODEL (description 'Test model.', materialized table);\n\nSELECT 1 AS "
                "id, 'prod_version' AS label\n"
            ),
            changed_upstream_sql=(
                "MODEL (description 'Test model.', materialized table);\n\nSELECT 1 AS "
                "id, 'dev_version' AS label\n"
            ),
            downstream_sql=(
                "MODEL (description 'Test model.', materialized table);\n\n"
                "SELECT id, label || '_downstream' AS label FROM __ref(\"upstream\")\n"
            ),
            prod_build_command=("--no-color", "build", "--target", "prod"),
            dev_build_command=(
                "--no-color",
                "build",
                "--target",
                "dev",
                "--select",
                "downstream",
                "--defer-clone-from",
                "prod",
            ),
            expected_stdout_fragments=(
                "Prephase  defer clone",
                "First run (1)",
                "downstream",
                "\u2713 Completed successfully",
            ),
            unexpected_stdout_fragments=("cannot build selected scope",),
            expected_prod_upstream_rows=((1, "prod_version"),),
            expected_dev_upstream_rows=((1, "prod_version"),),
            expected_dev_downstream_rows=((1, "prod_version_downstream"),),
            expected_fingerprint_rows=(("model", "downstream"), ("model", "upstream")),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_selected_downstream_when_building_with_defer_clone_then_clones_boundary(
    tmp_path: Path,
    test_case: DeferCloneBuildE2ETestCase,
) -> None:
    assert test_case.expected_stdout_fragments
    assert_defer_clone_build_case(tmp_path=tmp_path, test_case=test_case)


@pytest.mark.parametrize(
    "test_case",
    [
        SelectionAwareStalenessBuildE2ETestCase(
            description="out of selection changed upstream warns without rerunning leaf",
            project_name="selection_aware_staleness_build",
            initial_command=("--no-color", "build"),
            mixed_command=(
                "--no-color",
                "build",
                "--selection-diagnostics",
                "--select",
                "b",
                "c",
            ),
            replan_command=("--no-color", "build", "--selection-diagnostics", "--select", "c"),
            expected_mixed_stdout_fragments=(
                "selected model 'c' will build on",
                "- a",
                "\u2713 Completed successfully",
            ),
            expected_replan_stdout_fragments=(
                "selected model 'c' will build on",
                "- a",
            ),
            unexpected_replan_stdout_fragments=("table      c",),
            expected_c_rows=((1,), (2,)),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_changed_unselected_upstream_when_building_leaf_then_warns_and_noops(
    tmp_path: Path,
    test_case: SelectionAwareStalenessBuildE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files={
            "sqlbuild_project.toml": (
                f'name = "{test_case.project_name}"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                f'database = "{test_case.project_name}.duckdb"\n'
            ),
            "sql/models/a.sql": "MODEL (description 'Test model a.', materialized table);\n\nselect 1 as id\n",
            "sql/models/b.sql": "MODEL (description 'Test model b.', materialized table);\n\nselect 1 as id\n",
            "sql/models/c.sql": (
                "MODEL (description 'Test model c.', materialized table);\n\n"
                'select id from __ref("a") union all select id from __ref("b")\n'
            ),
        },
    )
    db_path: Path = project_dir / f"{test_case.project_name}.duckdb"
    initial_result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.initial_command,
        project_dir=project_dir,
    )
    (project_dir / "sql" / "models" / "a.sql").write_text(
        "MODEL (description 'Test model a.', materialized table);\n\nselect 10 as id\n",
        encoding="utf-8",
    )
    (project_dir / "sql" / "models" / "b.sql").write_text(
        "MODEL (description 'Test model b.', materialized table);\n\nselect 2 as id\n",
        encoding="utf-8",
    )
    mixed_result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.mixed_command,
        project_dir=project_dir,
    )
    replan_result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.replan_command,
        project_dir=project_dir,
    )
    c_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT id FROM main.c ORDER BY id",
    )
    mixed_output: str = mixed_result.stdout + mixed_result.stderr
    replan_output: str = replan_result.stdout + replan_result.stderr

    assert initial_result.returncode == 0
    assert mixed_result.returncode == 0
    assert replan_result.returncode == 0
    expected_fragment: str
    for expected_fragment in test_case.expected_mixed_stdout_fragments:
        assert expected_fragment in mixed_output
    for expected_fragment in test_case.expected_replan_stdout_fragments:
        assert expected_fragment in replan_output
    unexpected_fragment: str
    for unexpected_fragment in test_case.unexpected_replan_stdout_fragments:
        assert unexpected_fragment not in replan_output
    assert tuple(c_rows) == test_case.expected_c_rows


@pytest.mark.parametrize(
    "test_case",
    [
        DirectChangesOnlyBuildE2ETestCase(
            description="direct build persists function hashes in model metadata",
            expected_exit_code=0,
            expected_output_fragments=("fact_orders",),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_direct_function_dependency_when_building_then_persists_function_hash_metadata(
    test_case: DirectChangesOnlyBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="direct_function_metadata_build",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "direct_function_metadata_build"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n'
            ),
            "sql/functions/sql/is_large_order.sql": (
                "FUNCTION (description 'Test function is_large_order.', arguments "
                "(amount INTEGER), returns BOOLEAN);\n\namount > 100\n"
            ),
            "sql/models/fact_orders.sql": (
                'MODEL (description "Test model fact_orders.", materialized '
                'table);\n\nSELECT __udf("is_large_order")(150) AS is_large\n'
            ),
        },
    )

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in build_result.stdout, build_result.stdout
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT metadata_json_b64 FROM main._sqlbuild_fingerprints "
            "WHERE node_name = 'fact_orders' ORDER BY ts DESC LIMIT 1"
        ),
    )
    metadata_json: str = base64.b64decode(str(rows[0][0])).decode("utf-8")
    metadata_payload: dict[str, Any] = json.loads(metadata_json)
    local_function_hashes: dict[str, Any] = metadata_payload["local_function_hashes"]
    assert set(local_function_hashes) == {"is_large_order"}
    assert local_function_hashes["is_large_order"]


@pytest.mark.parametrize(
    "test_case",
    [
        DirectChangesOnlyBuildE2ETestCase(
            description="direct changes-only persists plan-time source freshness observation",
            expected_exit_code=0,
            expected_output_fragments=("Plan ready  1 selected", "orders", "TOTAL=1"),
            unexpected_output_fragments=("Plan ready  0 selected",),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_source_freshness_changes_during_build_when_appending_then_persists_plan_time_value(
    test_case: DirectChangesOnlyBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="direct_source_freshness_plan_time_persistence",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "direct_source_freshness_plan_time_persistence"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    expression: SELECT 1 AS order_id\n"
                "    freshness:\n"
                "      strategy: sql\n"
                "      type: integer\n"
                "      query: SELECT data_version FROM freshness_control\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Test model orders.", materialized table);\n\nSELECT '
                '* FROM __source("raw_orders")\n'
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="CREATE TABLE freshness_control AS SELECT 0 AS data_version",
    )
    initial_build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert initial_build_result.returncode == 0, (
        initial_build_result.stdout + initial_build_result.stderr
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="UPDATE freshness_control SET data_version = 1",
    )
    (project_dir / "sql" / "models" / "orders.sql").write_text(
        (
            "MODEL (description 'Test model orders.', materialized table, "
            'post_hooks [inline_sql("UPDATE freshness_control SET data_version = 2")]);\n\n'
            'SELECT * FROM __source("raw_orders")\n'
        ),
        encoding="utf-8",
    )

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in build_result.stdout, build_result.stdout
    freshness_control_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="SELECT data_version FROM freshness_control",
    )
    freshness_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT source_name, data_version FROM main._sqlbuild_source_freshness "
            "ORDER BY data_version"
        ),
    )
    assert freshness_control_rows == [(2,)]
    assert freshness_rows == [("raw_orders", "0"), ("raw_orders", "1")]


@pytest.mark.parametrize(
    "test_case",
    [
        DirectChangesOnlyBuildE2ETestCase(
            description="direct source freshness appends independent successful branch only",
            expected_exit_code=1,
            expected_output_fragments=("orders", "payments", "FAIL"),
            expected_failed_sql_fragment="CAST('bad' AS INTEGER)",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_independent_source_branch_failure_when_building_then_appends_successful_source_only(
    test_case: DirectChangesOnlyBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="direct_source_freshness_independent_branch_build",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "direct_source_freshness_independent_branch_build"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    expression: SELECT 1 AS order_id\n"
                "    freshness:\n"
                "      strategy: sql\n"
                "      type: integer\n"
                "      query: SELECT 1 AS data_version\n"
                "  - name: raw_payments\n    description: Test source raw_payments.\n"
                "    expression: SELECT 1 AS payment_id\n"
                "    freshness:\n"
                "      strategy: sql\n"
                "      type: integer\n"
                "      query: SELECT 1 AS data_version\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Test model orders.", materialized table);\n\nSELECT '
                '* FROM __source("raw_orders")\n'
            ),
            "sql/models/payments.sql": (
                'MODEL (description "Test model payments.", materialized '
                'table);\n\nSELECT * FROM __source("raw_payments")\n'
            ),
        },
    )
    initial_build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert initial_build_result.returncode == 0, (
        initial_build_result.stdout + initial_build_result.stderr
    )
    first_changes_only_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert first_changes_only_result.returncode == 0, (
        first_changes_only_result.stdout + first_changes_only_result.stderr
    )
    (project_dir / "sql" / "sources" / "raw.yml").write_text(
        "sources:\n"
        "  - name: raw_orders\n    description: Test source raw_orders.\n"
        "    expression: SELECT 1 AS order_id\n"
        "    freshness:\n"
        "      strategy: sql\n"
        "      type: integer\n"
        "      query: SELECT 2 AS data_version\n"
        "  - name: raw_payments\n    description: Test source raw_payments.\n"
        "    expression: SELECT 1 AS payment_id\n"
        "    freshness:\n"
        "      strategy: sql\n"
        "      type: integer\n"
        "      query: SELECT 2 AS data_version\n",
        encoding="utf-8",
    )
    (project_dir / "sql" / "models" / "payments.sql").write_text(
        "MODEL (description 'Test model payments.', materialized table);\n\nSELECT "
        "CAST('bad' AS INTEGER) AS payment_id\n",
        encoding="utf-8",
    )
    execution_json_path: Path = project_dir / "target" / "failed-build.json"

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--json-output", str(execution_json_path)),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in build_result.stdout + build_result.stderr
    execution_payload: dict[str, object] = json.loads(
        execution_json_path.read_text(encoding="utf-8")
    )
    assets: dict[str, dict[str, object]] = {
        str(asset["name"]): asset
        for asset in execution_payload["assets"]  # type: ignore[index]
    }
    failed_asset: dict[str, object] = assets["payments"]
    assert failed_asset["status"] == "failed"
    assert test_case.expected_failed_sql_fragment is not None
    assert test_case.expected_failed_sql_fragment in str(failed_asset["failed_sql"])
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT source_name, COUNT(*) FROM main._sqlbuild_source_freshness "
            "GROUP BY source_name ORDER BY source_name"
        ),
    )
    assert rows == [("raw_orders", 2), ("raw_payments", 1)]


@pytest.mark.parametrize(
    "test_case",
    [
        DirectChangesOnlyBuildE2ETestCase(
            description="source freshness error blocks affected branch but unrelated branch runs",
            expected_exit_code=1,
            expected_output_fragments=(
                "dim_customers",
                "SKIP",
                "OK",
                "Blocked by source freshness error",
            ),
            unexpected_output_fragments=("Source freshness", "age errors:"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_source_freshness_error_when_building_then_blocks_only_affected_branch(
    test_case: DirectChangesOnlyBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="direct_source_freshness_error_blocks_branch_build",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "direct_source_freshness_error_blocks_branch_build"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": build_freshness_error_branch_source_yml(
                order_id=1,
                customer_id=1,
                order_freshness_query="SELECT CURRENT_TIMESTAMP AS data_version",
                customer_freshness_query="SELECT CURRENT_TIMESTAMP AS data_version",
            ),
            "sql/models/stg_orders.sql": (
                'MODEL (description "Test model stg_orders.", materialized '
                'view);\n\nSELECT * FROM __source("raw_orders")\n'
            ),
            "sql/models/fact_orders.sql": (
                'MODEL (description "Test model fact_orders.", materialized '
                'table);\n\nSELECT * FROM __ref("stg_orders")\n'
            ),
            "sql/models/dim_customers.sql": (
                'MODEL (description "Test model dim_customers.", materialized '
                'table);\n\nSELECT * FROM __source("raw_customers")\n'
            ),
        },
    )
    initial_build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert initial_build_result.returncode == 0, (
        initial_build_result.stdout + initial_build_result.stderr
    )
    (project_dir / "sql" / "sources" / "raw.yml").write_text(
        build_freshness_error_branch_source_yml(
            order_id=2,
            customer_id=2,
            order_freshness_query=(
                "SELECT CAST('2000-01-01 00:00:00' AS TIMESTAMP) AS data_version"
            ),
            customer_freshness_query="SELECT CURRENT_TIMESTAMP AS data_version",
        ),
        encoding="utf-8",
    )

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    output: str = build_result.stdout + build_result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in output, output
    fact_orders_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="SELECT order_id FROM main.fact_orders ORDER BY order_id",
    )
    dim_customers_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="SELECT customer_id FROM main.dim_customers ORDER BY customer_id",
    )
    assert fact_orders_rows == [(1,)]
    assert dim_customers_rows == [(2,)]


@pytest.mark.parametrize(
    "test_case",
    [
        DirectChangesOnlyBuildE2ETestCase(
            description="direct source freshness shared downstream failure blocks all sources",
            expected_exit_code=1,
            expected_output_fragments=("fact_orders", "FAIL"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_shared_downstream_failure_when_building_then_blocks_all_source_appends(
    test_case: DirectChangesOnlyBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="direct_source_freshness_shared_failure_build",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "direct_source_freshness_shared_failure_build"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    expression: SELECT 1 AS order_id\n"
                "    freshness:\n"
                "      strategy: sql\n"
                "      type: integer\n"
                "      query: SELECT 1 AS data_version\n"
                "  - name: raw_payments\n    description: Test source raw_payments.\n"
                "    expression: SELECT 1 AS payment_id, 1 AS order_id\n"
                "    freshness:\n"
                "      strategy: sql\n"
                "      type: integer\n"
                "      query: SELECT 1 AS data_version\n"
            ),
            "sql/models/fact_orders.sql": (
                "MODEL (description 'Test model fact_orders.', materialized table);\n\n"
                'SELECT o.order_id, p.payment_id FROM __source("raw_orders") o '
                'JOIN __source("raw_payments") p USING (order_id)\n'
            ),
        },
    )
    initial_build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert initial_build_result.returncode == 0, (
        initial_build_result.stdout + initial_build_result.stderr
    )
    first_changes_only_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert first_changes_only_result.returncode == 0, (
        first_changes_only_result.stdout + first_changes_only_result.stderr
    )
    (project_dir / "sql" / "sources" / "raw.yml").write_text(
        "sources:\n"
        "  - name: raw_orders\n    description: Test source raw_orders.\n"
        "    expression: SELECT 1 AS order_id\n"
        "    freshness:\n"
        "      strategy: sql\n"
        "      type: integer\n"
        "      query: SELECT 2 AS data_version\n"
        "  - name: raw_payments\n    description: Test source raw_payments.\n"
        "    expression: SELECT 1 AS payment_id, 1 AS order_id\n"
        "    freshness:\n"
        "      strategy: sql\n"
        "      type: integer\n"
        "      query: SELECT 2 AS data_version\n",
        encoding="utf-8",
    )
    (project_dir / "sql" / "models" / "fact_orders.sql").write_text(
        "MODEL (description 'Test model fact_orders.', materialized table);\n\nSELECT "
        "CAST('bad' AS INTEGER) AS order_id\n",
        encoding="utf-8",
    )

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in build_result.stdout + build_result.stderr
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT source_name, COUNT(*) FROM main._sqlbuild_source_freshness "
            "GROUP BY source_name ORDER BY source_name"
        ),
    )
    assert rows == [("raw_orders", 1), ("raw_payments", 1)]


@pytest.mark.parametrize(
    "test_case",
    [
        DirectPythonBuildHardeningE2ETestCase(
            description="ingress Python failure blocks downstream source load and model",
            project_name="python_build_ingress_failure_project",
            command=("--no-color", "build", "--select", "+fact_orders"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_ingress_failure_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_ingress_failure_project.duckdb"\n'
                ),
                "python/nodes/tasks/prepare/asset.py": (
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def prepare_orders(ctx):\n"
                    "    '''Test task prepare_orders.'''\n    raise "
                    "RuntimeError('prepare failed')\n"
                ),
                "python/nodes/loaders/raw/loader.py": (
                    "from python.nodes.tasks.prepare.asset import prepare_orders\n"
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace', depends_on=(prepare_orders,))\n"
                    "def raw_orders(ctx):\n"
                    "    '''Test loader raw_orders.'''\n    return [{'order_id': 1}]\n"
                ),
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
            },
            expected_exit_code=1,
            expected_output_fragments=(
                "Python ingress (1)",
                "python    asset     prepare_orders",
                "FAIL",
                "Python node failures:",
            ),
            expected_absent_tables=("raw_orders", "fact_orders"),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="ingress hard skip blocks downstream source load and model",
            project_name="python_build_ingress_skip_project",
            command=("--no-color", "build", "--select", "+fact_orders"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_ingress_skip_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_ingress_skip_project.duckdb"\n'
                ),
                "python/nodes/tasks/prepare/asset.py": (
                    "from sqlbuild.compiler.python_nodes.types import SkipMode\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def prepare_orders(ctx):\n"
                    "    '''Test task prepare_orders.'''\n    return "
                    "ctx.skip(reason='no input', mode=SkipMode.HARD)\n"
                ),
                "python/nodes/loaders/raw/loader.py": (
                    "from python.nodes.tasks.prepare.asset import prepare_orders\n"
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace', depends_on=(prepare_orders,))\n"
                    "def raw_orders(ctx):\n"
                    "    '''Test loader raw_orders.'''\n    return [{'order_id': 1}]\n"
                ),
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=(
                "Python ingress (1)",
                "python    asset     prepare_orders",
                "SKIP",
                "no input",
                "fact_orders          SKIP     upstream prepare_orders was not run",
                "Skipped (3):\n  2  upstream prepare_orders was not run: fact_orders, raw_orders\n",
            ),
            expected_absent_tables=("raw_orders", "fact_orders"),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="non json python result payload fails at producer",
            project_name="python_build_non_json_result_project",
            command=("--no-color", "build", "--select", "produce_bad_result"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_non_json_result_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_non_json_result_project.duckdb"\n'
                ),
                "python/nodes/tasks/bad/asset.py": (
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def produce_bad_result(ctx):\n"
                    "    '''Test task produce_bad_result.'''\n    return "
                    "ctx.result(payload={'bad': {'a', 'b'}})\n"
                ),
            },
            expected_exit_code=1,
            expected_output_fragments=(
                "produce_bad_result",
                "non-JSON-serializable payload",
            ),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="non json python result metadata fails at producer",
            project_name="python_build_non_json_metadata_project",
            command=("--no-color", "build", "--select", "produce_bad_metadata"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_non_json_metadata_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_non_json_metadata_project.duckdb"\n'
                ),
                "python/nodes/tasks/bad/asset.py": (
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def produce_bad_metadata(ctx):\n"
                    "    '''Test task produce_bad_metadata.'''\n    return "
                    "ctx.result(payload={}, metadata={'bad': {'a', 'b'}})\n"
                ),
            },
            expected_exit_code=1,
            expected_output_fragments=(
                "produce_bad_metadata",
                "non-JSON-serializable metadata",
            ),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="read-side Python failure fails build after SQL succeeds",
            project_name="python_build_read_side_failure_project",
            command=("--no-color", "build", "--select", "fact_orders fail_after_fact"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_read_side_failure_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_read_side_failure_project.duckdb"\n'
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    expression: SELECT 1 AS order_id\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
                "python/nodes/tasks/profile/asset.py": (
                    "from sqlbuild.refs import model\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset(depends_on=model('fact_orders'))\n"
                    "def fail_after_fact(ctx):\n"
                    "    '''Test task fail_after_fact.'''\n    raise "
                    "RuntimeError('profile failed')\n"
                ),
            },
            expected_exit_code=1,
            expected_output_fragments=(
                "fact_orders",
                "python    asset     fail_after_fact",
                "FAIL",
                "Python node failures:",
            ),
            expected_present_tables=("fact_orders",),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="read-side hard skip is reported after SQL succeeds",
            project_name="python_build_read_side_hard_skip_project",
            command=("--no-color", "build", "--select", "fact_orders skip_after_fact"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_read_side_hard_skip_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_read_side_hard_skip_project.duckdb"\n'
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    expression: SELECT 1 AS order_id\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
                "python/nodes/tasks/profile/asset.py": (
                    "from sqlbuild.compiler.python_nodes.types import SkipMode\n"
                    "from sqlbuild.refs import model\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset(depends_on=model('fact_orders'))\n"
                    "def skip_after_fact(ctx):\n"
                    "    '''Test task skip_after_fact.'''\n    return "
                    "ctx.skip(reason='no profile needed', mode=SkipMode.HARD)\n"
                ),
                "python/nodes/tasks/profile/checks.py": (
                    "from python.nodes.tasks.profile.asset import skip_after_fact\n"
                    "from sqlbuild.checks import check\n\n"
                    "@check(depends_on=skip_after_fact)\n"
                    "def profile_present(ctx):\n"
                    "    '''The profile is present.'''\n    return ctx.pass_()\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=(
                "fact_orders",
                "python    asset     skip_after_fact",
                "SKIP",
                "no profile needed",
                "upstream skip_after_fact was not run",
                "WARN=1  FAIL=0",
            ),
            expected_present_tables=("fact_orders",),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="read-side soft skip is reported after SQL succeeds",
            project_name="python_build_read_side_soft_skip_project",
            command=("--no-color", "build", "--select", "fact_orders soft_skip_after_fact"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_read_side_soft_skip_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_read_side_soft_skip_project.duckdb"\n'
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    expression: SELECT 1 AS order_id\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
                "python/nodes/tasks/profile/asset.py": (
                    "from sqlbuild.compiler.python_nodes.types import SkipMode\n"
                    "from sqlbuild.refs import model\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset(depends_on=model('fact_orders'))\n"
                    "def soft_skip_after_fact(ctx):\n"
                    "    '''Test task soft_skip_after_fact.'''\n    return "
                    "ctx.skip(reason='optional profile skipped', mode=SkipMode.SOFT)\n"
                ),
                "python/nodes/tasks/profile/checks.py": (
                    "from python.nodes.tasks.profile.asset import soft_skip_after_fact\n"
                    "from sqlbuild.checks import check\n\n"
                    "@check(depends_on=soft_skip_after_fact)\n"
                    "def soft_profile_present(ctx):\n"
                    "    '''The profile is present.'''\n    return ctx.pass_()\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=(
                "fact_orders",
                "python    asset     soft_skip_after_fact",
                "SKIP",
                "optional profile skipped",
                "upstream soft_skip_after_fact was not run",
                "WARN=0  FAIL=0",
            ),
            expected_present_tables=("fact_orders",),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="no-python suppresses read-side Python but keeps ingress Python",
            project_name="python_build_no_python_project",
            command=("--no-color", "build", "--select", "+fact_orders", "--no-python"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_no_python_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_no_python_project.duckdb"\n'
                ),
                "python/nodes/tasks/prepare/asset.py": (
                    "from pathlib import Path\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def prepare_orders(ctx):\n"
                    "    '''Test task prepare_orders.'''\n    marker = "
                    "Path(__file__).parents[4].joinpath('prepared.txt')\n"
                    "    marker.write_text('prepared')\n"
                    "    return ctx.result(payload={'order_id': 3})\n"
                ),
                "python/nodes/loaders/raw/loader.py": (
                    "from python.nodes.tasks.prepare.asset import prepare_orders\n"
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace', depends_on=(prepare_orders,))\n"
                    "def raw_orders(ctx):\n"
                    "    '''Test loader raw_orders.'''\n    return [{'order_id': 3}]\n"
                ),
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_orders.sql": (
                    'MODEL (description "Test model fact_orders.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_orders")\n'
                ),
                "python/nodes/tasks/profile/asset.py": (
                    "from pathlib import Path\n"
                    "from sqlbuild.refs import model\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset(depends_on=model('fact_orders'))\n"
                    "def profile_fact(ctx):\n"
                    "    '''Test task profile_fact.'''\n    marker = "
                    "Path(__file__).parents[4].joinpath('profile.txt')\n"
                    "    marker.write_text('profiled')\n"
                    "    return ctx.result()\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=(
                "python    asset     prepare_orders",
                "OK",
            ),
            expected_present_tables=("raw_orders", "fact_orders"),
            expected_markers=(("prepared.txt", "prepared"),),
            expected_absent_paths=("profile.txt",),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="source relation resolves in direct read-side Python task",
            project_name="python_build_source_relation_project",
            command=("--no-color", "build", "--select", "+raw_orders profile_raw_orders"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_source_relation_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_source_relation_project.duckdb"\n'
                ),
                "python/nodes/loaders/raw/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def raw_orders(ctx):\n"
                    "    '''Test loader raw_orders.'''\n    return [{'order_id': 5}]\n"
                ),
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_orders\n    description: Test source raw_orders.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: order_id\n"
                    "        type: BIGINT\n"
                ),
                "python/nodes/tasks/profile/asset.py": (
                    "from pathlib import Path\n"
                    "from sqlbuild.refs import source\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset(depends_on=source('raw_orders'))\n"
                    "def profile_raw_orders(ctx):\n"
                    "    '''Test task profile_raw_orders.'''\n    relation = "
                    "ctx.relation(source('raw_orders'))\n"
                    "    value = ctx.query(f'SELECT order_id FROM {relation}').fetchall()[0][0]\n"
                    "    marker = Path(__file__).parents[4].joinpath('source_profile.txt')\n"
                    "    marker.write_text(str(value))\n"
                    "    return ctx.result(metadata={'source_order_id': value})\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=(
                "python    asset     profile_raw_orders",
                "OK",
            ),
            expected_present_tables=("raw_orders",),
            expected_markers=(("source_profile.txt", "5"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_python_lifecycle_edge_case_when_building_then_direct_build_hardens_behavior(
    test_case: DirectPythonBuildHardeningE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files=test_case.repo_files,
    )
    db_path: Path = project_dir / f"{test_case.project_name}.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    combined_output: str = result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in combined_output
    table_name: str
    for table_name in test_case.expected_present_tables:
        assert table_exists(db_path=db_path, table_name=table_name)
    for table_name in test_case.expected_absent_tables:
        assert not db_path.exists() or not table_exists(db_path=db_path, table_name=table_name)
    marker_path: str
    expected_marker_text: str
    for marker_path, expected_marker_text in test_case.expected_markers:
        assert (project_dir / marker_path).read_text(encoding="utf-8") == expected_marker_text
    absent_path: str
    for absent_path in test_case.expected_absent_paths:
        assert not (project_dir / absent_path).exists()


@pytest.mark.parametrize(
    "test_case",
    [
        DirectPythonBuildHardeningE2ETestCase(
            description="direct build fails when skipped intermediate target is missing",
            project_name="direct_build_missing_intermediate_project",
            command=("--no-color", "build", "--select", "raw_events"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "direct_build_missing_intermediate_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "direct_build_missing_intermediate_project.duckdb"\n'
                ),
                "python/nodes/loaders/raw/fetch_events/loader.py": (
                    "from sqlbuild.loaders import loader\n"
                    "\n"
                    "\n"
                    "@loader(write_strategy='replace', columns=[\n"
                    "    {'name': 'event_id', 'type': 'BIGINT'},\n"
                    "])\n"
                    "def fetch_events(ctx):\n"
                    "    '''Test loader fetch_events.'''\n"
                    "    return [{'event_id': 1}]\n"
                ),
                "python/nodes/loaders/raw/raw_events/loader.py": (
                    "from sqlbuild.loaders import loader\n"
                    "from python.nodes.loaders.raw.fetch_events.loader import fetch_events\n"
                    "\n"
                    "\n"
                    "@loader(depends_on=[fetch_events])\n"
                    "def raw_events(ctx):\n"
                    "    '''Test loader raw_events.'''\n"
                    "    events = ctx.loader(fetch_events)\n"
                    "    ctx.execute_sql(f'CREATE OR REPLACE TABLE {ctx.destination} "
                    "AS SELECT event_id FROM {events.destination}')\n"
                ),
                "python/nodes/loaders/raw/__init__.py": (
                    "from .fetch_events.loader import fetch_events\n"
                    "from .raw_events.loader import raw_events\n"
                ),
                "sql/sources/raw.yml": "sources:\n  - name: raw_events\n    description: Test source raw_events.\n    managed: true\n",
            },
            expected_exit_code=1,
            expected_output_fragments=("requires intermediate loader 'fetch_events'",),
        ),
        DirectPythonBuildHardeningE2ETestCase(
            description="direct build no-python source only warns and skips task ingress",
            project_name="direct_build_no_python_source_only_project",
            command=("--no-color", "build", "--select", "raw_events", "--no-python"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "direct_build_no_python_source_only_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "direct_build_no_python_source_only_project.duckdb"\n'
                ),
                "python/nodes/tasks/prepare/asset.py": (
                    "from pathlib import Path\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def prepare_events(ctx):\n"
                    "    '''Test task prepare_events.'''\n    marker = "
                    "Path(__file__).parents[4].joinpath('prepared.txt')\n"
                    "    marker.write_text('prepared')\n"
                    "    return ctx.result()\n"
                ),
                "python/nodes/loaders/raw/loader.py": (
                    "from sqlbuild.loaders import loader\n"
                    "from python.nodes.tasks.prepare.asset import prepare_events\n\n"
                    "@loader(write_strategy='replace', depends_on=[prepare_events])\n"
                    "def raw_events(ctx):\n"
                    "    '''Test loader raw_events.'''\n    return [{'event_id': 1}]\n"
                ),
                "python/nodes/loaders/raw/__init__.py": "from .loader import raw_events\n",
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_events\n    description: Test source raw_events.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: event_id\n"
                    "        type: BIGINT\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=("source    raw_events", "unselected upstream asset"),
            expected_present_tables=("raw_events",),
            expected_absent_paths=("prepared.txt",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_direct_source_only_build_when_loader_has_ingress_then_enforces_source_policy(
    tmp_path: Path,
    test_case: DirectPythonBuildHardeningE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files=test_case.repo_files,
    )
    db_path: Path = project_dir / f"{test_case.project_name}.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    output: str = result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in output
    table_name: str
    for table_name in test_case.expected_present_tables:
        assert table_exists(db_path=db_path, table_name=table_name)
    absent_path: str
    for absent_path in test_case.expected_absent_paths:
        assert not (project_dir / absent_path).exists()


@pytest.mark.parametrize(
    "test_case",
    [
        DirectPythonBuildHardeningE2ETestCase(
            description="direct build reuses existing intermediate target without rerunning loader",
            project_name="direct_build_existing_intermediate_project",
            command=("--no-color", "build", "--select", "raw_events"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "direct_build_existing_intermediate_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "direct_build_existing_intermediate_project.duckdb"\n'
                ),
                "python/nodes/loaders/raw/fetch_events/loader.py": (
                    "from sqlbuild.loaders import loader\n"
                    "\n"
                    "\n"
                    "@loader(write_strategy='replace', columns=[\n"
                    "    {'name': 'event_id', 'type': 'BIGINT'},\n"
                    "])\n"
                    "def fetch_events(ctx):\n"
                    "    '''Test loader fetch_events.'''\n"
                    "    return [{'event_id': 1}]\n"
                ),
                "python/nodes/loaders/raw/raw_events/loader.py": (
                    "from sqlbuild.loaders import loader\n"
                    "from python.nodes.loaders.raw.fetch_events.loader import fetch_events\n"
                    "\n"
                    "\n"
                    "@loader(depends_on=[fetch_events])\n"
                    "def raw_events(ctx):\n"
                    "    '''Test loader raw_events.'''\n"
                    "    events = ctx.loader(fetch_events)\n"
                    "    ctx.execute_sql(f'CREATE OR REPLACE TABLE {ctx.destination} "
                    "AS SELECT event_id FROM {events.destination}')\n"
                ),
                "python/nodes/loaders/raw/__init__.py": (
                    "from .fetch_events.loader import fetch_events\n"
                    "from .raw_events.loader import raw_events\n"
                ),
                "sql/sources/raw.yml": "sources:\n  - name: raw_events\n    description: Test source raw_events.\n    managed: true\n",
            },
            expected_exit_code=0,
            expected_output_fragments=("source    raw_events",),
            expected_present_tables=("raw_events",),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_existing_intermediate_target_when_building_source_only_then_reuses_target(
    tmp_path: Path,
    test_case: DirectPythonBuildHardeningE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files=test_case.repo_files,
    )
    setup_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load", "--select", "fetch_events"),
        project_dir=project_dir,
    )
    assert setup_result.returncode == 0, setup_result.stdout + setup_result.stderr

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert "loader    fetch_events" not in result.stdout
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in result.stdout
    db_path: Path = project_dir / f"{test_case.project_name}.duckdb"
    table_name: str
    for table_name in test_case.expected_present_tables:
        assert table_exists(db_path=db_path, table_name=table_name)


@pytest.mark.parametrize(
    "test_case",
    [
        DirectPythonBuildHardeningE2ETestCase(
            description="build json includes Python node results",
            project_name="python_build_json_project",
            command=("--no-color", "build", "--select", "observed_orders"),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_build_json_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_build_json_project.duckdb"\n'
                ),
                "python/nodes/assets/orders/asset.py": (
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def observed_orders(ctx):\n"
                    "    '''Test asset observed_orders.'''\n    return "
                    "ctx.result(metadata={'uri': 's3://orders'}, materialized=False)\n"
                ),
            },
            expected_exit_code=0,
            expected_output_fragments=("python    asset     observed_orders", "OK"),
            expected_json_assets=(("observed_orders", "success"),),
            expected_json_status="success",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_python_asset_with_json_output_when_building_then_json_includes_python_result(
    test_case: DirectPythonBuildHardeningE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files=test_case.repo_files,
    )
    json_output_path: Path = project_dir / "target" / "build.json"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "build",
            "--json-output",
            str(json_output_path),
            "--select",
            "observed_orders",
        ),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in result.stdout
    payload: dict[str, object] = json.loads(json_output_path.read_text(encoding="utf-8"))
    assert payload["status"] == test_case.expected_json_status
    assets: dict[str, dict[str, object]] = {
        str(asset["name"]): asset
        for asset in payload["assets"]  # type: ignore[index]
    }
    asset_name: str
    expected_status: str
    for asset_name, expected_status in test_case.expected_json_assets:
        assert assets[asset_name]["status"] == expected_status
    assert assets["observed_orders"]["kind"] == "asset"
    assert assets["observed_orders"]["metadata"] == {"uri": "s3://orders"}
    assert assets["observed_orders"]["materialized"] is False
    assert payload["summary"]["nodes"] == {
        "pass_count": 1,
        "warn_count": 0,
        "fail_count": 0,
        "timeout_count": 0,
        "skip_count": 0,
        "ignored_count": 0,
        "insufficient_count": 0,
        "not_run_count": 0,
        "total_count": 1,
    }


@pytest.mark.parametrize(
    "test_case",
    [
        PythonBuildE2ETestCase(
            description="build executes full Python SQL Python spine in lifecycle order",
            expected_exit_code=0,
            expected_execution_fragments=(
                "Python ingress (2)",
                "Python read-side (3)",
                "python    asset     prepare_orders",
                "python    asset     publish_prepared_orders",
                "python    asset     profile_fact_orders",
                "python    asset     export_fact_orders",
                "python    asset     notify_fact_orders",
            ),
            expected_table_names=("window_orders", "raw_orders", "fact_orders"),
            expected_notify_text="7",
            expected_fact_orders_rows=((7,),),
            expected_asset_payload={"order_id": 7},
            expected_asset_materialized="true",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_python_sql_python_spine_when_building_then_orders_python_around_sql(
    test_case: PythonBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_sql_python_spine_build_project",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "python_sql_python_spine_build_project"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "python_sql_python_spine_build_project.duckdb"\n'
            ),
            "python/nodes/loaders/window/loader.py": (
                "from sqlbuild.loaders import loader\n\n"
                "@loader(\n"
                "    destination='window_orders',\n"
                "    write_strategy='replace',\n"
                "    columns=[{'name': 'order_id', 'type': 'BIGINT'}],\n"
                ")\n"
                "def load_window_orders(ctx):\n"
                "    '''Test loader load_window_orders.'''\n    return [{'order_id': 7}]\n"
            ),
            "python/nodes/tasks/prepare/asset.py": (
                "from python.nodes.loaders.window.loader import load_window_orders\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset(depends_on=load_window_orders)\n"
                "def prepare_orders(ctx):\n"
                "    '''Test task prepare_orders.'''\n    rows = ctx.query('SELECT "
                "order_id FROM window_orders').fetchall()\n"
                "    return ctx.result(payload={'order_id': rows[0][0]})\n"
            ),
            "python/nodes/assets/prepare/asset.py": (
                "from pathlib import Path\n"
                "from python.nodes.tasks.prepare.asset import prepare_orders\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset(depends_on=prepare_orders)\n"
                "def publish_prepared_orders(ctx):\n"
                "    '''Test asset publish_prepared_orders.'''\n    payload = "
                "ctx.result_of(node_function=prepare_orders).payload\n"
                "    marker = Path(__file__).parents[4].joinpath('prepared_order_id.txt')\n"
                "    marker.write_text(str(payload['order_id']))\n"
                "    return ctx.result(payload=payload, materialized=True)\n"
            ),
            "python/nodes/loaders/raw/loader.py": (
                "from pathlib import Path\n"
                "from python.nodes.assets.prepare.asset import publish_prepared_orders\n"
                "from sqlbuild.loaders import loader\n\n"
                "@loader(write_strategy='replace', depends_on=(publish_prepared_orders,))\n"
                "def raw_orders(ctx):\n"
                "    '''Test loader raw_orders.'''\n    marker = "
                "Path(__file__).parents[4].joinpath('prepared_order_id.txt')\n"
                "    return [{'order_id': int(marker.read_text())}]\n"
            ),
            "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    managed: true\n"
                "    columns:\n"
                "      - name: order_id\n"
                "        type: BIGINT\n"
            ),
            "sql/models/fact_orders.sql": (
                'MODEL (description "Test model fact_orders.", materialized '
                'table);\n\nSELECT * FROM __source("raw_orders")\n'
            ),
            "python/nodes/tasks/profile/asset.py": (
                "from sqlbuild.refs import model\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset(depends_on=model('fact_orders'))\n"
                "def profile_fact_orders(ctx):\n"
                "    '''Test task profile_fact_orders.'''\n    relation = "
                "ctx.relation(model('fact_orders'))\n"
                "    order_id = ctx.query(f'SELECT order_id FROM {relation}').fetchall()[0][0]\n"
                "    return ctx.result(payload={'order_id': order_id}, metadata={'rows': 1})\n"
            ),
            "python/nodes/assets/export/asset.py": (
                "from python.nodes.tasks.profile.asset import profile_fact_orders\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset(depends_on=profile_fact_orders)\n"
                "def export_fact_orders(ctx):\n"
                "    '''Test asset export_fact_orders.'''\n    payload = "
                "ctx.result_of(node_function=profile_fact_orders).payload\n"
                "    return ctx.result(payload=payload, metadata={'exported': True})\n"
            ),
            "python/nodes/tasks/notify/asset.py": (
                "from pathlib import Path\n"
                "from python.nodes.assets.export.asset import export_fact_orders\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset(depends_on=export_fact_orders)\n"
                "def notify_fact_orders(ctx):\n"
                "    '''Test task notify_fact_orders.'''\n    payload = "
                "ctx.result_of(node_function=export_fact_orders).payload\n"
                "    output = Path(__file__).parents[4].joinpath('notify.txt')\n"
                "    output.write_text(str(payload['order_id']))\n"
                "    return ctx.result(metadata={'notified': True})\n"
            ),
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "+fact_orders +notify_fact_orders"),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_execution_fragments:
        assert fragment in result.stdout
    execution_output: str = result.stdout[result.stdout.index("Execution  sqb build") :]
    assert execution_output.index("window_orders") < execution_output.index("prepare_orders")
    assert execution_output.index("prepare_orders") < execution_output.index(
        "publish_prepared_orders"
    )
    assert execution_output.index("raw_orders") < execution_output.index("fact_orders")
    assert execution_output.index("fact_orders") < execution_output.index("profile_fact_orders")
    assert execution_output.index("profile_fact_orders") < execution_output.index(
        "export_fact_orders"
    )
    assert execution_output.index("export_fact_orders") < execution_output.index(
        "notify_fact_orders"
    )
    assert (project_dir / "notify.txt").read_text(encoding="utf-8") == (
        test_case.expected_notify_text
    )
    db_path: Path = project_dir / "python_sql_python_spine_build_project.duckdb"
    table_name: str
    for table_name in test_case.expected_table_names:
        assert table_exists(db_path=db_path, table_name=table_name)
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT order_id FROM fact_orders",
    )
    assert tuple(rows) == test_case.expected_fact_orders_rows
    asset_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT payload_json_b64, materialized FROM _sqlbuild_node_results "
            "WHERE node_type = 'asset' AND node_name = 'publish_prepared_orders'"
        ),
    )
    assert len(asset_rows) == 1
    assert json.loads(base64.b64decode(asset_rows[0][0]).decode("utf-8")) == (
        test_case.expected_asset_payload
    )
    assert asset_rows[0][1] == test_case.expected_asset_materialized


@pytest.mark.parametrize(
    "test_case",
    [
        PythonPersistedResultBuildE2ETestCase(
            description="later task reads persisted history and explicit run id",
            expected_exit_code=0,
            expected_consumed_text="84:42:failed:True:84,42:2",
            expected_success_values=(84, 42),
            expected_failed_status="failed",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_prior_python_task_result_when_later_task_reads_result_then_uses_persisted_state(
    test_case: PythonPersistedResultBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_persisted_result_project",
        repo_files={
            "sqlbuild_project.toml": (
                'extra_paths = ["consumed.txt"]\n'
                'name = "python_persisted_result_project"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "python_persisted_result_project.duckdb"\n'
            ),
            "python/nodes/tasks/produce/asset.py": (
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def produce_result(ctx):\n"
                "    '''Test task produce_result.'''\n    return "
                "ctx.result(payload={'value': 42}, metadata={'source': 'first'})\n"
            ),
        },
    )

    first_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "produce_result"),
        project_dir=project_dir,
    )
    first_run_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "python_persisted_result_project.duckdb",
        sql="SELECT run_id FROM _sqlbuild_node_results WHERE node_name = 'produce_result'",
    )
    first_run_id: str = str(first_run_rows[0][0])
    (project_dir / "python" / "nodes" / "tasks" / "produce" / "asset.py").write_text(
        (
            "from sqlbuild.assets import asset\n\n"
            "@asset\n"
            "def produce_result(ctx):\n"
            "    '''Test task produce_result.'''\n    return "
            "ctx.result(payload={'value': 84}, metadata={'source': 'second'})\n"
        ),
        encoding="utf-8",
    )
    updated_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "produce_result"),
        project_dir=project_dir,
    )
    (project_dir / "python" / "nodes" / "tasks" / "produce" / "asset.py").write_text(
        (
            "from sqlbuild.assets import asset\n\n"
            "@asset\n"
            "def produce_result(ctx):\n"
            "    '''Test task produce_result.'''\n    raise RuntimeError('producer "
            "failed after previous success')\n"
        ),
        encoding="utf-8",
    )
    failed_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "produce_result"),
        project_dir=project_dir,
    )
    failed_run_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "python_persisted_result_project.duckdb",
        sql=(
            "SELECT run_id FROM _sqlbuild_node_results "
            "WHERE node_name = 'produce_result' AND status = 'failed'"
        ),
    )
    failed_run_id: str = str(failed_run_rows[0][0])
    consume_dir: Path = project_dir / "python" / "nodes" / "tasks" / "consume"
    consume_dir.mkdir(parents=True)
    (consume_dir / "asset.py").write_text(
        (
            "from pathlib import Path\n"
            "from python.nodes.tasks.produce.asset import produce_result\n"
            "from sqlbuild.assets import asset\n\n"
            "@asset\n"
            "def consume_result(ctx):\n"
            "    '''Test task consume_result.'''\n    latest = "
            "ctx.result_of(node_function=produce_result)\n"
            f"    first = ctx.result_of(node_function=produce_result, run_id='{first_run_id}')\n"
            f"    failed = ctx.result_of(node_function=produce_result, run_id='{failed_run_id}')\n"
            "    history = ctx.results_of(node_function=produce_result, limit=2)\n"
            "    values = ','.join(str(item.payload['value']) for item in history)\n"
            "    output = Path(__file__).parents[4].joinpath('consumed.txt')\n"
            "    output.write_text(\n"
            "        f\"{latest.payload['value']}:{first.payload['value']}:\"\n"
            '        f"{failed.status}:{failed.payload is None}:{values}:"\n'
            '        f"{len(history)}"\n'
            "    )\n"
            "    return ctx.result(metadata={'consumed': True})\n"
        ),
        encoding="utf-8",
    )
    second_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "consume_result"),
        project_dir=project_dir,
    )

    assert first_result.returncode == test_case.expected_exit_code, (
        first_result.stdout + first_result.stderr
    )
    assert updated_result.returncode == test_case.expected_exit_code, (
        updated_result.stdout + updated_result.stderr
    )
    assert failed_result.returncode == 1, failed_result.stdout + failed_result.stderr
    assert second_result.returncode == test_case.expected_exit_code, (
        second_result.stdout + second_result.stderr
    )
    assert "produce_result" not in second_result.stdout
    assert (project_dir / "consumed.txt").read_text(encoding="utf-8") == (
        test_case.expected_consumed_text
    )
    result_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "python_persisted_result_project.duckdb",
        sql=(
            "SELECT node_name, status, payload_json_b64, metadata_json_b64 "
            "FROM _sqlbuild_node_results WHERE node_name = 'produce_result' "
            "ORDER BY ts DESC"
        ),
    )
    assert len(result_rows) == 3
    assert result_rows[0][1] == test_case.expected_failed_status
    rows_by_status: defaultdict[str, list[tuple[Any, ...]]] = defaultdict(list)
    for row in result_rows:
        rows_by_status[str(row[1])].append(row)
    successful_values: tuple[int, ...] = tuple(
        int(json.loads(base64.b64decode(row[2]).decode("utf-8"))["value"])
        for row in rows_by_status["success"]
    )
    assert successful_values == test_case.expected_success_values
    successful_metadata: tuple[object, ...] = tuple(
        json.loads(base64.b64decode(row[3]).decode("utf-8"))["source"]
        for row in rows_by_status["success"]
    )
    assert successful_metadata == ("second", "first")


@pytest.mark.parametrize(
    "test_case",
    [
        PythonLoaderPersistedResultBuildE2ETestCase(
            description="later task reads prior persisted loader result",
            expected_exit_code=0,
            expected_loader_text="raw_events:raw_events:1",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_prior_loader_result_when_later_task_reads_result_then_uses_loader_summary(
    test_case: PythonLoaderPersistedResultBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_persisted_loader_result_project",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "python_persisted_loader_result_project"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "python_persisted_loader_result_project.duckdb"\n'
            ),
            "python/nodes/loaders/events/loader.py": (
                "from sqlbuild.loaders import loader\n\n"
                "@loader(write_strategy='replace')\n"
                "def raw_events(ctx):\n"
                "    '''Test loader raw_events.'''\n    return [{'event_id': 1}]\n"
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_events\n    description: Test source raw_events.\n"
                "    managed: true\n"
                "    columns:\n"
                "      - name: event_id\n"
                "        type: BIGINT\n"
            ),
            "sql/models/fact_events.sql": (
                'MODEL (description "Test model fact_events.", materialized '
                'table);\n\nSELECT * FROM __source("raw_events")\n'
            ),
            "python/nodes/tasks/consume/asset.py": (
                "from pathlib import Path\n"
                "from python.nodes.loaders.events.loader import raw_events\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def consume_loader_result(ctx):\n"
                "    '''Test task consume_loader_result.'''\n    result = "
                "ctx.result_of(node_function=raw_events)\n"
                "    output = Path(__file__).parents[4].joinpath('loader_result.txt')\n"
                "    output.write_text(\n"
                "        f\"{result.metadata['loader_name']}:{result.metadata['source_name']}:\"\n"
                "        f\"{result.metadata['rows_loaded']}\"\n"
                "    )\n"
                "    return ctx.result()\n"
            ),
        },
    )

    build_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "fact_events"),
        project_dir=project_dir,
    )
    consume_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "consume_loader_result"),
        project_dir=project_dir,
    )

    assert build_result.returncode == test_case.expected_exit_code, (
        build_result.stdout + build_result.stderr
    )
    assert consume_result.returncode == test_case.expected_exit_code, (
        consume_result.stdout + consume_result.stderr
    )
    assert "raw_events" not in consume_result.stdout
    assert (project_dir / "loader_result.txt").read_text(encoding="utf-8") == (
        test_case.expected_loader_text
    )


@pytest.mark.parametrize(
    "test_case",
    (
        PythonLoaderStatusResultBuildE2ETestCase(
            description="failed loader persists failed result row",
            project_name="python_failed_loader_result_project",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_failed_loader_result_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_failed_loader_result_project.duckdb"\n'
                ),
                "python/nodes/loaders/events/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def raw_events(ctx):\n"
                    "    '''Test loader raw_events.'''\n    raise RuntimeError('loader failed')\n"
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_events\n    description: Test source raw_events.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: event_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_events.sql": (
                    'MODEL (description "Test model fact_events.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_events")\n'
                ),
            },
            command=("--no-color", "build", "--select", "fact_events"),
            expected_exit_code=1,
            expected_rows=(
                ("raw_events", "failed", "Loader read failed: RuntimeError: loader failed"),
            ),
        ),
        PythonLoaderStatusResultBuildE2ETestCase(
            description="each failed loader's row names the phase it failed in and why",
            project_name="python_loader_failure_phases_project",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_loader_failure_phases_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_loader_failure_phases_project.duckdb"\n'
                ),
                "python/nodes/loaders/read_failed/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def read_failed(ctx):\n"
                    "    '''A feed that is down.'''\n"
                    "    raise RuntimeError('feed unavailable')\n"
                ),
                "python/nodes/loaders/cancelled_feed/loader.py": (
                    "import asyncio\n\n"
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def cancelled_feed(ctx):\n"
                    "    '''A feed whose client cancels its own request.'''\n"
                    "    raise asyncio.CancelledError()\n"
                ),
                "python/nodes/loaders/write_failed/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def write_failed(ctx):\n"
                    "    '''A feed whose rows do not fit the declared column.'''\n"
                    "    return [{'event_id': 'not a number'}]\n"
                ),
                "python/nodes/loaders/healthy_feed/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def healthy_feed(ctx):\n"
                    "    '''A feed that loads.'''\n"
                    "    return [{'event_id': 1}]\n"
                ),
                "sql/sources/raw.yml": "sources:\n"
                + "".join(
                    f"  - name: {name}\n    description: Feed {name}.\n    managed: true\n"
                    "    columns:\n      - name: event_id\n        type: BIGINT\n"
                    for name in ("read_failed", "cancelled_feed", "write_failed", "healthy_feed")
                ),
            },
            command=("--no-color", "build"),
            expected_exit_code=1,
            expected_rows=(
                (
                    "cancelled_feed",
                    "failed",
                    "Loader read failed: CancelledError raised without a message",
                ),
                ("healthy_feed", "success", None),
                ("read_failed", "failed", "Loader read failed: RuntimeError: feed unavailable"),
                (
                    "write_failed",
                    "failed",
                    "Loader write failed: column event_id: Cast error: Cannot cast string "
                    "'not a number' to value of Int64 type; pin a type for event_id in columns "
                    "that holds every value",
                ),
            ),
        ),
        PythonLoaderStatusResultBuildE2ETestCase(
            description="skipped loader persists skipped result row",
            project_name="python_skipped_loader_result_project",
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "python_skipped_loader_result_project"\n'
                    'adapter = "duckdb"\n\n'
                    "[connection]\n"
                    'database = "python_skipped_loader_result_project.duckdb"\n'
                ),
                "python/nodes/tasks/prepare/asset.py": (
                    "from sqlbuild.compiler.python_nodes.types import SkipMode\n"
                    "from sqlbuild.assets import asset\n\n"
                    "@asset\n"
                    "def prepare_events(ctx):\n"
                    "    '''Test task prepare_events.'''\n    return "
                    "ctx.skip(reason='no input', mode=SkipMode.HARD)\n"
                ),
                "python/nodes/loaders/events/loader.py": (
                    "from python.nodes.tasks.prepare.asset import prepare_events\n"
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace', depends_on=(prepare_events,))\n"
                    "def raw_events(ctx):\n"
                    "    '''Test loader raw_events.'''\n    return [{'event_id': 1}]\n"
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_events\n    description: Test source raw_events.\n"
                    "    managed: true\n"
                    "    columns:\n"
                    "      - name: event_id\n"
                    "        type: BIGINT\n"
                ),
                "sql/models/fact_events.sql": (
                    'MODEL (description "Test model fact_events.", materialized '
                    'table);\n\nSELECT * FROM __source("raw_events")\n'
                ),
            },
            command=("--no-color", "build", "--select", "+fact_events"),
            expected_exit_code=0,
            expected_rows=(("raw_events", "skipped", "upstream prepare_events was not run"),),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_loader_status_result_when_building_then_persists_loader_status_row(
    test_case: PythonLoaderStatusResultBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        repo_files=test_case.repo_files,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert (
        tuple(
            query_duckdb(
                db_path=project_dir / f"{test_case.project_name}.duckdb",
                sql=(
                    "SELECT node_name, status, split_part(error_message, ' (File ', 1) "
                    "FROM _sqlbuild_node_results WHERE node_type = 'loader' ORDER BY node_name"
                ),
            )
        )
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PythonTargetConfigBuildE2ETestCase(
            description="local override of schema and loader_schema",
            project_target_lines='schema = "dev"\nloader_schema = "raw_dev"\n',
            local_target_lines='schema = "dev_local"\nloader_schema = "raw_local"\n',
            expected_settings={
                "name": "dev",
                "database": None,
                "schema": "dev_local",
                "loader_schema": "raw_local",
                "database_preserved": False,
                "schema_preserved": False,
                "default_schema": None,
            },
        ),
        PythonTargetConfigBuildE2ETestCase(
            description="a lifecycle sink shares the provider and its target",
            project_target_lines='schema = "dev"\nloader_schema = "raw_dev"\n',
            local_target_lines='schema = "dev_local"\nloader_schema = "raw_local"\n',
            expected_settings={
                "name": "dev",
                "database": None,
                "schema": "dev_local",
                "loader_schema": "raw_local",
                "database_preserved": False,
                "schema_preserved": False,
                "default_schema": None,
            },
            extra_files=(("python/event_sinks/events.py", _TARGET_PROBE_SINK),),
        ),
        PythonTargetConfigBuildE2ETestCase(
            description="loader_schema falls back to the target schema",
            project_target_lines='schema = "dev"\n',
            local_target_lines='schema = "dev_local"\n',
            expected_settings={
                "name": "dev",
                "database": None,
                "schema": "dev_local",
                "loader_schema": "dev_local",
                "database_preserved": False,
                "schema_preserved": False,
                "default_schema": None,
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_local_target_override_when_running_python_then_every_context_sees_resolved_target(
    test_case: PythonTargetConfigBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_target_config_project",
        repo_files={
            "sqlbuild_project.toml": (
                'extra_paths = ["target_config.jsonl"]\n'
                'name = "python_target_config_project"\n'
                'adapter = "duckdb"\n'
                'default_target = "dev"\n\n'
                "[connection]\n"
                'database = "python_target_config_project.duckdb"\n\n'
                "[targets.dev]\n" + test_case.project_target_lines
            ),
            **node_module_files("python/nodes/recorder.py", _TARGET_CONFIG_RECORDER),
            "python/providers/target_probe.py": (
                "from python.nodes.recorder import record\n"
                "from sqlbuild.providers import Provider\n\n"
                "class TargetProbe(Provider):\n"
                "    '''Test provider TargetProbe.'''\n\n"
                "    def setup(self, ctx):\n"
                "        record(ctx, 'provider')\n"
            ),
            "python/nodes/tasks/configured/asset.py": (
                "from python.providers.target_probe import TargetProbe\n"
                "from python.nodes.recorder import record\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def configured_task(ctx, target_probe: TargetProbe):\n"
                "    '''Test task configured_task.'''\n"
                "    record(ctx, 'asset')\n"
                "    return ctx.result()\n"
            ),
            "python/nodes/loaders/raw/loader.py": (
                "from python.providers.target_probe import TargetProbe\n"
                "from python.nodes.recorder import record\n"
                "from sqlbuild.loaders import loader\n\n"
                "@loader(write_strategy='replace')\n"
                "def raw_orders(ctx, target_probe: TargetProbe):\n"
                "    '''Test loader raw_orders.'''\n"
                "    record(ctx, 'loader')\n"
                "    return [{'order_id': 1}]\n"
            ),
            "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
            "python/nodes/checks/configured/checks.py": (
                "from python.providers.target_probe import TargetProbe\n"
                "from python.nodes.recorder import record\n"
                "from python.nodes.tasks.configured.asset import configured_task\n"
                "from sqlbuild.checks import check\n\n"
                "@check(depends_on=configured_task)\n"
                "def configured_check(ctx, target_probe: TargetProbe):\n"
                "    '''Test check configured_check.'''\n"
                "    record(ctx, 'check')\n"
                "    return ctx.pass_(message='recorded')\n"
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    managed: true\n"
                "    columns:\n"
                "      - name: order_id\n"
                "        type: BIGINT\n"
            ),
            **dict(test_case.extra_files),
        },
    )
    (project_dir / "sqlbuild_local.toml").write_text(
        "[targets.dev]\n" + test_case.local_target_lines, encoding="utf-8"
    )

    results: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *command), project_dir=project_dir)
        for command in (
            ("build", "--select", "configured_task", "raw_orders"),
            ("load", "--select", "raw_orders"),
            ("check", "--select", "configured_check"),
        )
    ]

    for result in results:
        assert result.returncode == 0, result.stdout + result.stderr
    recorded: list[dict[str, object]] = [
        json.loads(line)
        for line in (project_dir / "target_config.jsonl").read_text(encoding="utf-8").splitlines()
    ]
    # Each command (build, load, check) sets the provider up once, before its first node runs.
    assert [str(line.pop("node")) for line in recorded] == [
        "provider",
        "loader",
        "asset",
        "check",
        "provider",
        "loader",
        "provider",
        "check",
    ]
    assert all(line == test_case.expected_settings for line in recorded), recorded


@pytest.mark.parametrize(
    "test_case",
    [
        UnresolvedTargetSinkE2ETestCase(
            description="build fails before any sink provider is set up",
            command=("build",),
            expected_returncode=1,
            expected_output="Unknown connection 'warehouse' selected by target",
            expected_setups=[],
        ),
        UnresolvedTargetSinkE2ETestCase(
            description="compile also needs the target and fails before provider setup",
            command=("compile",),
            expected_returncode=1,
            expected_output="Unknown connection 'warehouse' selected by target",
            expected_setups=[],
        ),
        UnresolvedTargetSinkE2ETestCase(
            description="format needs no target and sets the provider up with None",
            command=("format", "--check"),
            expected_returncode=0,
            expected_output="Completed.",
            expected_setups=[None],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unresolvable_target_when_running_with_a_sink_then_only_target_free_commands_run(
    test_case: UnresolvedTargetSinkE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="unresolved_target_project",
        repo_files={
            "sqlbuild_project.toml": (
                'extra_paths = ["setups.jsonl"]\n'
                'name = "unresolved_target_project"\n'
                'adapter = "duckdb"\n'
                'default_target = "dev"\n\n'
                "[targets.dev]\n"
                'connection = "warehouse"\n'
                'schema = "dev"\n'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.', materialized table);\n\n"
                "SELECT 1 AS order_id\n"
            ),
            "python/providers/target_probe.py": (
                "import json\n"
                "from pathlib import Path\n"
                "from sqlbuild.providers import Provider\n\n"
                "class TargetProbe(Provider):\n"
                '    """Test provider TargetProbe."""\n\n'
                "    def setup(self, ctx):\n"
                "        line = None if ctx is None else ctx.target_config.name\n"
                "        with "
                "Path(__file__).parents[2].joinpath('setups.jsonl').open('a') as out:\n"
                "            out.write(json.dumps(line) + '\\n')\n"
            ),
            "python/event_sinks/events.py": _TARGET_PROBE_SINK,
            "setups.jsonl": "",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    assert result.returncode == test_case.expected_returncode, result.stdout + result.stderr
    assert test_case.expected_output in result.stdout + result.stderr
    setups: list[object] = [
        json.loads(line)
        for line in (project_dir / "setups.jsonl").read_text(encoding="utf-8").splitlines()
    ]
    assert setups == test_case.expected_setups


@pytest.mark.parametrize(
    "test_case",
    [
        CtxTargetSchemaE2ETestCase(
            description="a per-model schema has no loader location and fails no command",
            target_schema="s_${CTX:model.name}",
            expected_model_schema="s_orders",
            expected_loader_schema=None,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_ctx_templated_target_schema_when_running_then_python_sees_no_loader_schema(
    test_case: CtxTargetSchemaE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="ctx_target_project",
        repo_files={
            "sqlbuild_project.toml": (
                'extra_paths = ["target_config.jsonl"]\n'
                'name = "ctx_target_project"\n'
                'adapter = "duckdb"\n'
                'default_target = "dev"\n\n'
                "[connection]\n"
                'database = "ctx_target_project.duckdb"\n\n'
                "[targets.dev]\n"
                f'schema = "{test_case.target_schema}"\n'
            ),
            "sql/models/orders.sql": "MODEL (description 'Test model orders.');\n\nSELECT 1 AS order_id\n",
            **node_module_files("python/nodes/recorder.py", _TARGET_CONFIG_RECORDER),
            "python/nodes/loaders/raw/loader.py": (
                "from python.nodes.recorder import record\n"
                "from sqlbuild.loaders import loader\n\n"
                "@loader(write_strategy='replace')\n"
                "def raw_orders(ctx):\n"
                '    """Test loader raw_orders."""\n'
                "    record(ctx, 'loader')\n"
                "    return [{'order_id': 1}]\n"
            ),
            "python/nodes/loaders/raw/__init__.py": "from .loader import raw_orders\n",
            "python/nodes/tasks/configured/asset.py": (
                "from python.nodes.recorder import record\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def configured_task(ctx):\n"
                '    """Test task configured_task."""\n'
                "    record(ctx, 'asset')\n"
                "    return ctx.result()\n"
            ),
            "sql/sources/raw.yml": (
                "sources:\n"
                "  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    managed: true\n"
                "    schema: raw\n"
                "    columns:\n"
                "      - name: order_id\n"
                "        type: BIGINT\n"
            ),
        },
    )

    results: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *command), project_dir=project_dir)
        for command in (("build",), ("load",), ("check",))
    ]

    for result in results:
        assert result.returncode == 0, result.stdout + result.stderr
    db_path: Path = project_dir / "ctx_target_project.duckdb"
    assert table_exists(
        db_path=db_path, table_name="orders", schema=test_case.expected_model_schema
    )
    assert table_exists(db_path=db_path, table_name="raw_orders", schema="raw")
    recorded: list[dict[str, object]] = [
        json.loads(line)
        for line in (project_dir / "target_config.jsonl").read_text(encoding="utf-8").splitlines()
    ]
    assert [(line["node"], line["name"], line["loader_schema"]) for line in recorded] == [
        ("loader", "dev", test_case.expected_loader_schema),
        ("asset", "dev", test_case.expected_loader_schema),
        ("loader", "dev", test_case.expected_loader_schema),
    ], recorded
    # Python node results land in the adapter's default schema; no schema keeps the template.
    assert table_exists(db_path=db_path, table_name="_sqlbuild_node_results", schema="main")
    assert (
        query_duckdb(
            db_path=db_path,
            sql="SELECT schema_name FROM information_schema.schemata WHERE schema_name LIKE '%${%'",
        )
        == []
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PythonTargetIsolationBuildE2ETestCase(
            description="same node name reads only active target result",
            expected_exit_code=0,
            expected_consumed_text="dev",
            expected_target_rows=(
                ("dev", "dev"),
                ("prod", "prod"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_same_node_results_in_multiple_targets_when_reading_then_uses_active_target(
    test_case: PythonTargetIsolationBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="python_result_target_isolation_project",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "python_result_target_isolation_project"\n'
                'adapter = "duckdb"\n'
                'default_target = "dev"\n\n'
                "[connection]\n"
                'database = "python_result_target_isolation_project.duckdb"\n\n'
                "[targets.dev]\n"
                'schema = "dev"\n\n'
                "[targets.prod]\n"
                'schema = "prod"\n'
            ),
            "python/nodes/tasks/produce/asset.py": (
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def produce_result(ctx):\n"
                "    '''Test task produce_result.'''\n    return "
                "ctx.result(payload={'target': ctx.target})\n"
            ),
            "python/nodes/tasks/consume/asset.py": (
                "from pathlib import Path\n"
                "from python.nodes.tasks.produce.asset import produce_result\n"
                "from sqlbuild.assets import asset\n\n"
                "@asset\n"
                "def consume_result(ctx):\n"
                "    '''Test task consume_result.'''\n    result = "
                "ctx.result_of(node_function=produce_result)\n"
                "    output = Path(__file__).parents[4].joinpath('target_result.txt')\n"
                "    output.write_text(str(result.payload['target']))\n"
                "    return ctx.result()\n"
            ),
        },
    )

    (project_dir / "sqlbuild_local.toml").write_text('target = "dev"\n', encoding="utf-8")
    dev_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "produce_result"),
        project_dir=project_dir,
    )
    (project_dir / "sqlbuild_local.toml").write_text('target = "prod"\n', encoding="utf-8")
    prod_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "produce_result"),
        project_dir=project_dir,
    )
    (project_dir / "sqlbuild_local.toml").write_text('target = "dev"\n', encoding="utf-8")
    consume_result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "consume_result"),
        project_dir=project_dir,
    )

    assert dev_result.returncode == test_case.expected_exit_code, (
        dev_result.stdout + dev_result.stderr
    )
    assert prod_result.returncode == test_case.expected_exit_code, (
        prod_result.stdout + prod_result.stderr
    )
    assert consume_result.returncode == test_case.expected_exit_code, (
        consume_result.stdout + consume_result.stderr
    )
    assert (project_dir / "target_result.txt").read_text(encoding="utf-8") == (
        test_case.expected_consumed_text
    )
    target_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "python_result_target_isolation_project.duckdb",
        sql=(
            "SELECT target_schema, payload_json_b64 FROM ("
            "SELECT target_schema, payload_json_b64 FROM dev._sqlbuild_node_results "
            "WHERE node_name = 'produce_result' "
            "UNION ALL "
            "SELECT target_schema, payload_json_b64 FROM prod._sqlbuild_node_results "
            "WHERE node_name = 'produce_result'"
            ") ORDER BY target_schema"
        ),
    )
    decoded_rows: tuple[tuple[object, ...], ...] = tuple(
        (row[0], json.loads(base64.b64decode(row[1]).decode("utf-8"))["target"])
        for row in target_rows
    )
    assert decoded_rows == test_case.expected_target_rows


@pytest.mark.parametrize(
    "test_case",
    [
        BuildE2ETestCase(
            description="build materializes all tables views and seeds with correct data",
            expected_exit_code=0,
            expected_table_names=(
                "daily_order_partitioned",
                "daily_revenue",
                "dim_customers",
                "fact_orders",
            ),
            expected_view_names=("stg_customers", "stg_orders", "stg_payments"),
            expected_seed_names=("waffle_types",),
            expected_fact_orders_data=(
                (1, 1, "Classic Belgian", "completed"),
                (2, 1, "Cheddar Herb", "completed"),
                (3, 2, "Chicken and Waffle", "completed"),
                (4, 3, "Liege", "completed"),
                (5, 4, "Classic Belgian", "completed"),
                (6, 4, "Brussels", "completed"),
                (7, 5, "Everything Bagel", "cancelled"),
                (8, 1, "Liege", "completed"),
                (9, 2, "Chicken and Waffle", "preparing"),
                (10, 3, "Classic Belgian", "placed"),
            ),
            expected_fact_orders_python_udf_data=((1, True), (10, False)),
            expected_customer_orders_table_function_data=(
                (1, "Classic Belgian", 1700, "completed", True),
                (2, "Cheddar Herb", 1050, "completed", True),
                (8, "Liege", 950, "completed", True),
            ),
            expected_dim_customers_data=(
                (1, "Leslie", 3, 3700),
                (2, "Ron", 2, 4350),
                (3, "Ann", 2, 950),
                (4, "Ben", 2, 1600),
                (5, "April", 1, 0),
            ),
            expected_waffle_types_data=(
                (1, "Classic Belgian", "sweet", 850),
                (2, "Liege", "sweet", 950),
                (3, "Brussels", "sweet", 750),
                (4, "Cheddar Herb", "savory", 1050),
                (5, "Everything Bagel", "savory", 1100),
                (6, "Chicken and Waffle", "savory", 1450),
            ),
            expected_daily_revenue_data=(
                ("2026-04-01", 3, 6, 7100),
                ("2026-04-02", 3, 3, 2550),
                ("2026-04-03", 1, 1, 950),
            ),
            expected_daily_order_partitioned_data=(
                ("2026-04-01", 3, 6, 2),
                ("2026-04-02", 3, 3, 2),
                ("2026-04-03", 2, 3, 2),
                ("2026-04-04", 2, 6, 2),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_waffle_shop_project_when_running_build_then_warehouse_state_matches_expected(
    test_case: BuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)
    db_path: Path = project_dir / "waffle_shop.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    run_sql_path: Path = (
        project_dir / "target" / "run" / "sql" / "models" / "marts" / "fact_orders.sql"
    )
    assert run_sql_path.exists()
    run_sql: str = run_sql_path.read_text(encoding="utf-8")
    assert "CREATE OR REPLACE TABLE main.fact_orders__staging AS" in run_sql
    assert "ALTER TABLE main.fact_orders__staging RENAME TO fact_orders;" in run_sql

    table_name: str
    for table_name in test_case.expected_table_names:
        assert table_exists(db_path=db_path, table_name=table_name), (
            f"table {table_name} should exist"
        )

    view_name: str
    for view_name in test_case.expected_view_names:
        assert table_exists(db_path=db_path, table_name=view_name), f"view {view_name} should exist"

    seed_name: str
    for seed_name in test_case.expected_seed_names:
        assert table_exists(db_path=db_path, table_name=seed_name), f"seed {seed_name} should exist"

    fact_sql: str = (
        "SELECT order_id, customer_id, waffle_name, order_status "
        "FROM main.fact_orders ORDER BY order_id"
    )
    fact_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=fact_sql)
    assert tuple(tuple(r) for r in fact_rows) == test_case.expected_fact_orders_data

    python_udf_sql: str = (
        "SELECT order_id, is_completed_order_py FROM main.fact_orders "
        "WHERE order_id IN (1, 10) ORDER BY order_id"
    )
    python_udf_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=python_udf_sql)
    assert (
        tuple(tuple(r) for r in python_udf_rows) == test_case.expected_fact_orders_python_udf_data
    )

    table_function_sql: str = (
        "SELECT order_id, waffle_name, line_total_cents, order_status, is_completed_order "
        "FROM main.customer_orders(1) ORDER BY order_id"
    )
    table_function_rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path, sql=table_function_sql
    )
    assert (
        tuple(tuple(r) for r in table_function_rows)
        == test_case.expected_customer_orders_table_function_data
    )

    dim_sql: str = (
        "SELECT customer_id, first_name, lifetime_orders, lifetime_spend_cents "
        "FROM main.dim_customers ORDER BY customer_id"
    )
    dim_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=dim_sql)
    assert tuple(tuple(r) for r in dim_rows) == test_case.expected_dim_customers_data

    seed_sql: str = (
        "SELECT waffle_type_id, waffle_name, category, price_cents "
        "FROM main.waffle_types ORDER BY waffle_type_id"
    )
    seed_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=seed_sql)
    assert tuple(tuple(r) for r in seed_rows) == test_case.expected_waffle_types_data

    revenue_sql: str = (
        "SELECT CAST(revenue_date AS VARCHAR), order_count, "
        "waffles_sold, total_revenue_cents "
        "FROM main.daily_revenue ORDER BY revenue_date"
    )
    revenue_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=revenue_sql)
    assert tuple(tuple(r) for r in revenue_rows) == test_case.expected_daily_revenue_data

    partitioned_sql: str = (
        "SELECT CAST(order_date AS VARCHAR), order_count, "
        "waffles_ordered, unique_customers "
        "FROM main.daily_order_partitioned ORDER BY order_date"
    )
    partitioned_rows: list[tuple[Any, ...]] = query_duckdb(db_path=db_path, sql=partitioned_sql)
    assert (
        tuple(tuple(r) for r in partitioned_rows) == test_case.expected_daily_order_partitioned_data
    )


@pytest.mark.parametrize(
    "test_case",
    [
        MessagelessLoadFailureE2ETestCase(
            description="a load run raising a bare RuntimeError fails naming it",
            raised="RuntimeError()",
            expected_message="RuntimeError raised without a message",
        ),
        MessagelessLoadFailureE2ETestCase(
            description="a load run raising a bare KeyError fails naming it",
            raised="KeyError()",
            expected_message="KeyError raised without a message",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_that_raises_without_a_message_when_building_then_it_fails_naming_the_exception(
    tmp_path: Path, test_case: MessagelessLoadFailureE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="load_without_message",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "load_without_message"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "load_without_message.duckdb"\n\n'
                '[connections.landing]\nkind = "filesystem"\nroot = "landing"\n'
            ),
            "sql/sources/shop.yml": (
                "load:\n  name: shop\n  kind: files\n  connection: landing\n"
                "  path: orders/\n  format: csv\n  table_name: shop__orders\n"
                "sources:\n  - name: shop__orders\n    description: Orders.\n"
                "    columns:\n      - name: id\n        type: BIGINT\n"
            ),
        },
    )
    extlib: Path = tmp_path / "extlib"
    extlib.mkdir()
    _ = (extlib / "sitecustomize.py").write_text(
        _LOAD_RAISES_WITHOUT_MESSAGE.format(raised=test_case.raised), encoding="utf-8"
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
        env={
            "PYTHONPATH": os.pathsep.join(
                filter(None, (str(extlib), os.environ.get("PYTHONPATH")))
            ),
            "PYTHONDONTWRITEBYTECODE": "1",
        },
    )

    assert result.returncode == 1, test_case.description
    assert query_duckdb(
        db_path=project_dir / "load_without_message.duckdb",
        sql=(
            "SELECT node_name, status, split_part(error_message, ' (File ', 1) "
            "FROM _sqlbuild_node_results WHERE node_name = 'shop'"
        ),
    ) == [("shop", "failed", test_case.expected_message)], test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        SlowSessionCloseE2ETestCase(
            description="a load plan whose session is still closing exits after the close",
            command="plan",
            expected_line="✓ Plan complete",
        ),
        SlowSessionCloseE2ETestCase(
            description="a load build whose session is still closing exits after the close",
            command="build",
            expected_line="✓ Completed successfully",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_session_still_closing_when_the_command_ends_then_it_waits_and_exits_cleanly(
    tmp_path: Path, test_case: SlowSessionCloseE2ETestCase
) -> None:
    landing: Path = tmp_path / "landing" / "orders"
    landing.mkdir(parents=True)
    _ = (landing / "1.csv").write_text("id\n1\n", encoding="utf-8")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="slow_session_close",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "slow_session_close"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "slow_session_close.duckdb"\n\n'
                f'[connections.landing]\nkind = "filesystem"\nroot = "{landing.parent}"\n'
            ),
            "sql/sources/shop.yml": (
                "load:\n  name: shop\n  kind: files\n  connection: landing\n"
                "  path: orders/\n  format: csv\n  write_strategy: append\n"
                "  table_name: shop__orders\n"
                "sources:\n  - name: shop__orders\n    description: Orders.\n"
                "    columns:\n      - name: id\n        type: BIGINT\n"
            ),
        },
    )
    extlib: Path = tmp_path / "extlib"
    extlib.mkdir()
    _ = (extlib / "sitecustomize.py").write_text(_SLOW_SESSION_CLOSE, encoding="utf-8")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", test_case.command, "--select", "load:shop"),
        project_dir=project_dir,
        env={
            "PYTHONPATH": os.pathsep.join(
                filter(None, (str(extlib), os.environ.get("PYTHONPATH")))
            ),
            "PYTHONDONTWRITEBYTECODE": "1",
        },
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 0, output
    assert "FATAL" not in output, output
    assert test_case.expected_line in result.stdout, output
    assert "Closing warehouse sessions..." in result.stderr, output
    assert "✓ Warehouse sessions closed" in result.stderr, output
