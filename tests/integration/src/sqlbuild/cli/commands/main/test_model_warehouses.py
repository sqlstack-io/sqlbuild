"""A model's own `warehouse` names a target warehouse its node runs on, over its job's."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from _pytest.capture import CaptureResult

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    JobWarehouseOutputTestCase,
    JobWarehouseSwitchTestCase,
    ModelWarehouseChangeTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    CONCURRENCY_VARIABLE,
    install_writable_offline_snowflake,
    run_cli_exit_code,
    warehouse_switches,
    write_default_connection_project,
    write_job_warehouse_project,
    write_project_files,
)

_LARGE_ORDERS: dict[str, str] = {
    "sql/models/orders.sql": (
        "MODEL (description 'Step.', materialized table, warehouse 'large');\n"
        'SELECT 1 AS id FROM __ref("stg")\n'
    )
}
_DUCKDB_PROJECT: str = (
    'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "demo.duckdb"\n\n[targets.dev]\nschema = "main"\n'
)
_LOCAL_DUCKDB: str = (
    'adapter = "duckdb"\n\n[connections.local]\ndatabase = "dev.duckdb"\n\n'
    '[targets.dev]\nconnection = "local"\ndatabase = "dev"\n'
)
_VIEW_HEADER: str = 'MODEL (description "Orders.", materialized view'


@pytest.mark.parametrize(
    "test_case",
    [
        JobWarehouseSwitchTestCase(
            description="a model's own warehouse switches only its node, without any job",
            argv=("build",),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("LARGE_WH", "BUILD_WH"),
            extra_files=_LARGE_ORDERS,
        ),
        JobWarehouseSwitchTestCase(
            description="a model's own warehouse wins over the job selecting it",
            argv=("build", "--select", "stg", "job:orders_wh_job", "job:refunds_wh_job", "summary"),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("LARGE_WH", "ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files=_LARGE_ORDERS,
        ),
        JobWarehouseSwitchTestCase(
            description="a model's own warehouse wins over a job's whole-build warehouse",
            argv=("build", "--select", "stg", "job:orders_wh_job", "job:orders_copy_job"),
            expected_connect_warehouses=frozenset({"ORDERS_WH"}),
            expected_switches=("LARGE_WH", "ORDERS_WH"),
            extra_files=_LARGE_ORDERS,
        ),
        JobWarehouseSwitchTestCase(
            description="--warehouse wins over a model's own warehouse",
            argv=("build", "--warehouse", "cli"),
            expected_connect_warehouses=frozenset({"CLI_WH"}),
            expected_switches=(),
            extra_files=_LARGE_ORDERS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_naming_its_own_warehouse_when_building_then_its_node_runs_there(
    test_case: JobWarehouseSwitchTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.delenv(CONCURRENCY_VARIABLE, raising=False)
    write_job_warehouse_project(project_dir=tmp_path)
    write_project_files(project_dir=tmp_path, files=test_case.extra_files)
    connect_calls, executed_sql = install_writable_offline_snowflake(monkeypatch)

    exit_code: int = run_cli_exit_code(test_case.argv, tmp_path)

    captured: CaptureResult[str] = capsys.readouterr()
    assert (
        exit_code,
        {call.get("warehouse") for call in connect_calls},
        warehouse_switches(executed_sql),
    ) == (
        0,
        test_case.expected_connect_warehouses,
        test_case.expected_switches,
    ), captured.out + captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        JobWarehouseOutputTestCase(
            description="a plan names a model's own warehouse",
            argv=("plan",),
            expected_exit_code=0,
            expected_fragment="Model orders runs on warehouse LARGE_WH (large)",
            extra_files=_LARGE_ORDERS,
        ),
        JobWarehouseOutputTestCase(
            description="plan JSON maps a model to its warehouse",
            argv=("plan", "--json"),
            expected_exit_code=0,
            expected_fragment=(
                '"model_warehouses": {\n    "orders": {\n      "name": "large",\n'
                '      "warehouse": "LARGE_WH"\n    }\n  }'
            ),
            extra_files=_LARGE_ORDERS,
        ),
        JobWarehouseOutputTestCase(
            description="a plan says a model's own warehouse is not applied on a DuckDB-only run",
            argv=("plan",),
            expected_exit_code=0,
            expected_fragment=(
                "Warehouse large of model orders is not applied: duckdb has no warehouse"
            ),
            extra_files={**_LARGE_ORDERS, "sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
        JobWarehouseOutputTestCase(
            description="a model naming a warehouse its target does not define fails compile",
            argv=("plan",),
            expected_exit_code=1,
            expected_fragment=(
                "error[C261]: model 'orders' names warehouse 'larg', which target dev does not "
                "define"
            ),
            extra_files={
                "sql/models/orders.sql": (
                    "MODEL (description 'Step.', materialized table, warehouse 'larg');\n"
                    'SELECT 1 AS id FROM __ref("stg")\n'
                )
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_naming_a_warehouse_when_planning_then_output_names_it(
    test_case: JobWarehouseOutputTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_job_warehouse_project(project_dir=tmp_path)
    write_project_files(project_dir=tmp_path, files=test_case.extra_files)
    install_writable_offline_snowflake(monkeypatch)

    exit_code: int = run_cli_exit_code(test_case.argv, tmp_path)

    captured: CaptureResult[str] = capsys.readouterr()
    output: str = captured.out + captured.err
    assert (exit_code, test_case.expected_fragment in output) == (
        test_case.expected_exit_code,
        True,
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        ModelWarehouseChangeTestCase(
            description="giving a built view its own warehouse plans no rebuild",
            edited_header=f'{_VIEW_HEADER}, warehouse "large");',
            expected_reason="no_change",
        ),
        ModelWarehouseChangeTestCase(
            description="control: changing the view's materialization plans a rebuild",
            edited_header='MODEL (description "Orders.", materialized table);',
            expected_reason="config_changed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_built_model_when_its_warehouse_changes_then_the_plan_keeps_it(
    test_case: ModelWarehouseChangeTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_default_connection_project(project_dir=tmp_path, project_toml=_DUCKDB_PROJECT)
    model: Path = tmp_path / "sql" / "models" / "orders.sql"
    _ = model.write_text(f"{_VIEW_HEADER});\n\nSELECT 1 AS order_id\n", encoding="utf-8")
    built: int = run_cli_exit_code(("build",), tmp_path)
    _ = model.write_text(f"{test_case.edited_header}\n\nSELECT 1 AS order_id\n", encoding="utf-8")
    _ = capsys.readouterr()

    planned: int = run_cli_exit_code(("plan", "--json"), tmp_path)

    output: str = capsys.readouterr().out
    plan: dict[str, list[dict[str, str]]] = json.loads(output[output.index("{") :])
    assert (built, planned, plan["models"][0]["reason"]) == (
        0,
        0,
        test_case.expected_reason,
    ), output
