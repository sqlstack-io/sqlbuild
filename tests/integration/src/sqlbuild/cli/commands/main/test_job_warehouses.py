"""A build naming jobs runs each job's nodes on the job's warehouse, switching only on change."""

from __future__ import annotations

from pathlib import Path

import pytest
from _pytest.capture import CaptureResult

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    DynamicRefreshWarehouseTestCase,
    JobWarehouseOutputTestCase,
    JobWarehouseSwitchTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    CONCURRENCY_VARIABLE,
    dynamic_refresh_warehouses,
    install_writable_offline_snowflake,
    job_file,
    run_cli_exit_code,
    unit_test_sql,
    warehouse_switches,
    write_dynamic_job_project,
    write_job_warehouse_project,
    write_project_files,
    write_snowflake_warehouse_project,
)

_TYPO_JOB: dict[str, str] = {
    "orchestration/jobs/typo_wh_job.toml": job_file("typo_wh_job", "stg", "ordrs")
}
_TYPO_MESSAGE: str = (
    "error[C261]: orchestration/jobs/typo_wh_job.toml:6:13: job typo_wh_job names warehouse "
    "'ordrs', which target dev does not define"
)
_LOCAL_DUCKDB: str = (
    'adapter = "duckdb"\n\n[connections.local]\ndatabase = "dev.duckdb"\n\n'
    '[targets.dev]\nconnection = "local"\ndatabase = "dev"\n'
)
_LARGE_JOB: dict[str, str] = {
    "orchestration/jobs/large_job.toml": job_file("large_job", "orders", "large")
}
_LARGE_MODEL: dict[str, str] = {
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table, warehouse 'large');\n"
        "SELECT 1 AS order_id\n"
    )
}
_SHARED_FUNCTION: dict[str, str] = {
    "sql/functions/sql/udf__id_band.sql": (
        'FUNCTION (\n  description "Band of an id",\n  arguments (p_id INTEGER),\n'
        "  returns INTEGER,\n);\n\np_id * 10\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Step.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __ref("stg")\n'
    ),
    "sql/models/refunds.sql": (
        "MODEL (description 'Step.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __ref("orders_daily")\n'
    ),
    "orchestration/jobs/band_orders_job.toml": job_file(
        "band_orders_job", "kind:function", "orders"
    ),
    "orchestration/jobs/band_refunds_job.toml": job_file(
        "band_refunds_job", "kind:function", "refunds"
    ),
}
_BANDED_FIXTURE: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/shared_function_warehouses"
)
_SHARED_SEED: dict[str, str] = {
    **_SHARED_FUNCTION,
    "sql/seeds/order_bands.csv": "id\n1\n",
    "sql/seeds/order_bands.yml": (
        "seeds:\n  - name: order_bands\n    description: Bands.\n    columns:\n"
        "      - name: id\n        type: INTEGER\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Step.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __ref("stg")\n'
        'UNION ALL SELECT id FROM __seed("order_bands")\n'
    ),
    "sql/models/refunds.sql": (
        "MODEL (description 'Step.', materialized table);\n"
        'SELECT __udf("udf__id_band")(id) AS id FROM __ref("orders_daily")\n'
        'UNION ALL SELECT id FROM __seed("order_bands")\n'
    ),
}
_BANDED_MEMBERS: dict[str, str] = {
    **_SHARED_SEED,
    **{
        f"orchestration/{path.relative_to(_BANDED_FIXTURE).as_posix()}": path.read_text()
        for path in sorted(_BANDED_FIXTURE.rglob("*.toml"))
    },
}
_BOTH_JOBS: tuple[str, ...] = (
    "--select",
    "stg",
    "job:orders_wh_job",
    "job:refunds_wh_job",
    "summary",
)


@pytest.mark.parametrize(
    "test_case",
    [
        JobWarehouseSwitchTestCase(
            description="two jobs' nodes run on their own warehouses, switching only on change",
            argv=("build", *_BOTH_JOBS),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
        ),
        JobWarehouseSwitchTestCase(
            description="a function both jobs only build on takes neither's warehouse",
            argv=("build", *_BOTH_JOBS),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files=_SHARED_FUNCTION,
        ),
        JobWarehouseSwitchTestCase(
            description="DuckShop jobs sharing a function and a seed build together, sharing neither",
            argv=(
                "build",
                "--select",
                "job:order_bands_job",
                "job:banded_orders_job",
                "job:banded_refunds_job",
            ),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("ORDERS_WH", "BUILD_WH", "ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files=_BANDED_MEMBERS,
        ),
        JobWarehouseSwitchTestCase(
            description="their DuckShop group builds locally as one build the same way",
            argv=("build", "--select", "job_group:banded_job_group"),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("ORDERS_WH", "BUILD_WH", "ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files=_BANDED_MEMBERS,
        ),
        JobWarehouseSwitchTestCase(
            description="a function one job builds on runs on that job's warehouse, as a member does",
            argv=("build", "--select", "+job:orders_wh_job"),
            expected_connect_warehouses=frozenset({"ORDERS_WH"}),
            expected_switches=(),
            extra_files=_SHARED_FUNCTION,
        ),
        JobWarehouseSwitchTestCase(
            description="one job of a pair that conflicts as one build builds alone, as a server member does",
            argv=("build", "--select", "+job:refunds_alt_job"),
            expected_connect_warehouses=frozenset({"ALT_WH"}),
            expected_switches=(),
        ),
        JobWarehouseSwitchTestCase(
            description="a single named job's warehouse is the whole build's, its task included",
            argv=("build", "--select", "job:tasks_wh_job"),
            expected_connect_warehouses=frozenset({"TASKS_WH"}),
            expected_switches=(),
        ),
        JobWarehouseSwitchTestCase(
            description="a warehouse every named job shares runs upstream nodes outside them too",
            argv=("build", "--select", "stg", "job:orders_wh_job", "job:orders_copy_job"),
            expected_connect_warehouses=frozenset({"ORDERS_WH"}),
            expected_switches=(),
        ),
        JobWarehouseSwitchTestCase(
            description="--warehouse wins over every named job, even ones that would conflict",
            argv=("build", "--warehouse", "cli", *_BOTH_JOBS, "--select", "job:refunds_alt_job"),
            expected_connect_warehouses=frozenset({"CLI_WH"}),
            expected_switches=(),
        ),
        JobWarehouseSwitchTestCase(
            description="a SQL test covering nodes with and without a job warehouse stays put",
            argv=("build", *_BOTH_JOBS),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files={"tests/unit/test_refunds.sql": unit_test_sql("refunds", "summary")},
        ),
        JobWarehouseSwitchTestCase(
            description="a SQL test covering only one job's nodes runs on its warehouse",
            argv=("build", *_BOTH_JOBS),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=("REFUNDS_WH", "ORDERS_WH", "REFUNDS_WH", "BUILD_WH"),
            extra_files={"tests/unit/test_refunds.sql": unit_test_sql("refunds")},
        ),
        JobWarehouseSwitchTestCase(
            description="--no-job-settings keeps every node on the build's warehouse",
            argv=("build", "--no-job-settings", *_BOTH_JOBS),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=(),
        ),
        JobWarehouseSwitchTestCase(
            description="nodes selected without naming their job stay on the build's warehouse",
            argv=("build", "--select", "+refunds"),
            expected_connect_warehouses=frozenset({"BUILD_WH"}),
            expected_switches=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_named_jobs_with_warehouses_when_building_then_each_node_runs_on_its_jobs(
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
            description="a plan names each job's warehouse",
            argv=("plan", *_BOTH_JOBS),
            expected_exit_code=0,
            expected_fragment="Nodes of job orders_wh_job run on warehouse ORDERS_WH (orders)",
        ),
        JobWarehouseOutputTestCase(
            description="plan JSON maps each job to its warehouse",
            argv=("plan", "--json", *_BOTH_JOBS),
            expected_exit_code=0,
            expected_fragment=(
                '"job_warehouses": {\n    "orders_wh_job": {\n      "name": "orders",\n'
                '      "warehouse": "ORDERS_WH"\n    },'
            ),
        ),
        JobWarehouseOutputTestCase(
            description="the run context shows the jobs' warehouses beside the build's",
            argv=("build", "--verbose", *_BOTH_JOBS),
            expected_exit_code=0,
            expected_fragment=(
                'warehouse    BUILD_WH (sqlbuild_project.toml [targets.dev] build_warehouse = "build"); '
                "nodes of job orders_wh_job on ORDERS_WH (orders); nodes of job refunds_wh_job on "
                "REFUNDS_WH (refunds)"
            ),
        ),
        JobWarehouseOutputTestCase(
            description="two jobs giving one node different warehouses conflict",
            argv=("build", "--select", "job:refunds_wh_job", "job:refunds_alt_job"),
            expected_exit_code=1,
            expected_fragment=(
                "error[S027]: model:refunds is selected through jobs refunds_wh_job and "
                'refunds_alt_job, which set warehouse differently ("refunds" and "alt")'
            ),
        ),
        JobWarehouseOutputTestCase(
            description="two jobs naming one function give it different warehouses and conflict",
            argv=("build", "--select", "job:band_orders_job", "job:band_refunds_job"),
            expected_exit_code=1,
            expected_fragment=(
                "error[S027]: udf:udf__id_band is selected through jobs band_orders_job and "
                'band_refunds_job, which set warehouse differently ("orders" and "refunds")'
            ),
            extra_files=_SHARED_FUNCTION,
        ),
        JobWarehouseOutputTestCase(
            description="a seed a job's + reaches takes its warehouse, unlike a function",
            argv=("build", "--select", "job:orders_reach_job", "job:bands_refunds_job"),
            expected_exit_code=1,
            expected_fragment=("error[S027]: seed:order_bands is selected through jobs "),
            extra_files={
                **_SHARED_SEED,
                "orchestration/jobs/orders_reach_job.toml": job_file(
                    "orders_reach_job", "+orders", "orders"
                ),
                "orchestration/jobs/bands_refunds_job.toml": job_file(
                    "bands_refunds_job", "order_bands", "refunds"
                ),
            },
        ),
        JobWarehouseOutputTestCase(
            description="every conflicting node is listed at once",
            argv=(
                "build",
                "--select",
                "job:band_orders_job",
                "job:band_refunds_job",
                "job:refunds_wh_job",
                "job:refunds_alt_job",
            ),
            expected_exit_code=1,
            expected_fragment=(
                "model:refunds is selected through jobs refunds_wh_job and refunds_alt_job, which "
                'set warehouse differently ("refunds" and "alt")\nudf:udf__id_band is selected '
                "through jobs band_orders_job and band_refunds_job"
            ),
            extra_files=_SHARED_FUNCTION,
        ),
        JobWarehouseOutputTestCase(
            description="a job naming a warehouse its target does not define fails before planning",
            argv=("plan", *_BOTH_JOBS, "--select", "job:typo_wh_job"),
            expected_exit_code=1,
            expected_fragment=_TYPO_MESSAGE,
            extra_files=_TYPO_JOB,
        ),
        JobWarehouseOutputTestCase(
            description="a single job's unknown warehouse name fails the whole build",
            argv=("build", "--select", "job:typo_wh_job"),
            expected_exit_code=1,
            expected_fragment=_TYPO_MESSAGE,
            extra_files=_TYPO_JOB,
        ),
        JobWarehouseOutputTestCase(
            description="a job's unknown warehouse name fails compile at its setting",
            argv=("compile",),
            expected_exit_code=1,
            expected_fragment="orchestration/jobs/typo_wh_job.toml:6:13: job typo_wh_job names",
            extra_files=_TYPO_JOB,
        ),
        JobWarehouseOutputTestCase(
            description="a job's unknown warehouse name fails even without job settings",
            argv=("build", "--no-job-settings", "--select", "stg"),
            expected_exit_code=1,
            expected_fragment=_TYPO_MESSAGE,
            extra_files=_TYPO_JOB,
        ),
        JobWarehouseOutputTestCase(
            description="a job's unknown warehouse name fails compile on a DuckDB-only run",
            argv=("compile",),
            expected_exit_code=1,
            expected_fragment=_TYPO_MESSAGE,
            extra_files={**_TYPO_JOB, "sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
        JobWarehouseOutputTestCase(
            description="debug shows the warehouse each job's name means, flagging a bad one",
            argv=("debug", "--no-connection"),
            expected_exit_code=1,
            expected_fragment=(
                'job orders_wh_job warehouse: ORDERS_WH [OK job orders_wh_job warehouse = "orders"]'
            ),
        ),
        JobWarehouseOutputTestCase(
            description="debug shows a job's name as not applied on a DuckDB-only run",
            argv=("debug", "--no-connection"),
            expected_exit_code=0,
            expected_fragment=(
                "job orders_wh_job warehouse: not applied: duckdb has no warehouse "
                '[SKIP job orders_wh_job warehouse = "orders"]'
            ),
            extra_files={"sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
        JobWarehouseOutputTestCase(
            description="a job's defined name on a DuckDB-only run is not applied",
            argv=("plan", *_BOTH_JOBS),
            expected_exit_code=0,
            expected_fragment=(
                "Warehouse orders of job orders_wh_job is not applied: duckdb has no warehouse"
            ),
            extra_files={"sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
        JobWarehouseOutputTestCase(
            description="plan JSON says why a job's name is not applied on a DuckDB-only run",
            argv=("plan", "--json", *_BOTH_JOBS),
            expected_exit_code=0,
            expected_fragment=(
                '"orders_wh_job": {\n      "name": "orders",\n      "warehouse": null,\n'
                '      "not_applied": "duckdb has no warehouse"\n    }'
            ),
            extra_files={"sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_named_jobs_with_warehouses_when_planning_or_building_then_output_names_them(
    test_case: JobWarehouseOutputTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_job_warehouse_project(project_dir=tmp_path)
    write_project_files(project_dir=tmp_path, files=test_case.extra_files)
    monkeypatch.setenv("SQB_EXAMPLE_BAD_JOB_WH", "bad wh")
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
        DynamicRefreshWarehouseTestCase(
            description="a job switching its nodes to its warehouse leaves refreshes on the build's",
            argv=("build", "--select", "stg", "job:orders_wh_job", "job:dynamic_wh_job"),
            expected_refresh_warehouses=("BUILD_WH",),
        ),
        DynamicRefreshWarehouseTestCase(
            description="a single job's warehouse, the whole build's, still refreshes on the build's",
            argv=("build", "--select", "job:dynamic_wh_job"),
            expected_refresh_warehouses=("BUILD_WH",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_dynamic_model_built_through_a_job_when_created_then_it_refreshes_on_the_build_s(
    test_case: DynamicRefreshWarehouseTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_dynamic_job_project(project_dir=tmp_path)
    _, executed_sql = install_writable_offline_snowflake(monkeypatch)

    exit_code: int = run_cli_exit_code(test_case.argv, tmp_path)

    captured: CaptureResult[str] = capsys.readouterr()
    assert (exit_code, dynamic_refresh_warehouses(executed_sql)) == (
        0,
        test_case.expected_refresh_warehouses,
    ), captured.out + captured.err


@pytest.mark.parametrize(
    "test_case",
    [
        JobWarehouseOutputTestCase(
            description="a job naming a warehouse fails compile on a target defining no names",
            argv=("compile",),
            expected_exit_code=1,
            expected_fragment=(
                "error[C261]: orchestration/jobs/large_job.toml:6:13: job large_job names "
                "warehouse 'large', which target dev does not define"
            ),
            extra_files=_LARGE_JOB,
        ),
        JobWarehouseOutputTestCase(
            description="a model naming a warehouse fails compile on a target defining no names",
            argv=("compile",),
            expected_exit_code=1,
            expected_fragment=(
                "error[C261]: model 'orders' names warehouse 'large', which target dev does not "
                "define"
            ),
            extra_files=_LARGE_MODEL,
        ),
        JobWarehouseOutputTestCase(
            description="control: the job compiles on a DuckDB-only run, where it is not applied",
            argv=("compile",),
            expected_exit_code=0,
            expected_fragment="Project compiled",
            extra_files={**_LARGE_JOB, "sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
        JobWarehouseOutputTestCase(
            description="control: the model compiles on a DuckDB-only run, where it is not applied",
            argv=("compile",),
            expected_exit_code=0,
            expected_fragment="Project compiled",
            extra_files={**_LARGE_MODEL, "sqlbuild_local.toml": _LOCAL_DUCKDB},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_snowflake_target_defining_no_names_when_compiling_then_a_named_warehouse_fails(
    test_case: JobWarehouseOutputTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_snowflake_warehouse_project(project_dir=tmp_path, warehouses_section="", local_config="")
    write_project_files(project_dir=tmp_path, files=test_case.extra_files)
    install_writable_offline_snowflake(monkeypatch)

    exit_code: int = run_cli_exit_code(test_case.argv, tmp_path)

    captured: CaptureResult[str] = capsys.readouterr()
    output: str = captured.out + captured.err
    assert (exit_code, test_case.expected_fragment in output) == (
        test_case.expected_exit_code,
        True,
    ), output
