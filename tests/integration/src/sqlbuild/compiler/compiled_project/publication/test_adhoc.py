"""People check and launch ad-hoc commands through `sqb server`; workers run exactly what was resolved."""

import json
from pathlib import Path
from typing import Any
from urllib.error import HTTPError
from uuid import uuid4

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    AdhocAuditGateRerunTestCase,
    AdhocInheritedWindowTestCase,
    AdhocLoadVarsTestCase,
    AdhocRunTestCase,
    AdhocVerbTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    LOADED_ORDER_FILES,
    duckdb_rows,
    scheduled_worker,
    security_audit_rows,
    selected_nodes,
    sqlite_rows,
    wait_for_run,
    windowed_totals_warehouse,
    worker_statements,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_read,
    person_request,
    provision_person,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

WAREHOUSE_REFUSAL: str = (
    "the requested warehouse is not configured for this target on this location; "
    "no warehouse statement ran"
)


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocRunTestCase(
            description="a developer builds exactly the resolved selection",
            person="developer",
            command=["build", "--select", "customers"],
            expected_permissions=[["run.adhoc", True]],
            expected_status="success",
            expected_reason="worker executor completed and closed its connections",
            expected_statements=True,
            expected_customers_tables=1,
        ),
        AdhocRunTestCase(
            description="an unconfigured warehouse is refused before any statement, "
            "while a published job builds with its warehouse not applied on DuckDB",
            person="admin",
            command=["build", "--select", "customers", "--warehouse", "ANALYST_XS"],
            expected_permissions=[["run.adhoc", True], ["run.warehouse", True]],
            expected_status="failed",
            expected_reason=WAREHOUSE_REFUSAL,
            expected_statements=False,
            expected_customers_tables=0,
            # DuckDB has no session warehouse, so the published job builds and reports its
            # warehouse as not applied, as the CLI does.
            job_settings='\n[settings]\nwarehouse = "ANALYST_XS"\n',
            expected_scheduled_status="success",
            expected_worker_log=(
                "Warehouse ANALYST_XS of job annual_orders_job is not applied: "
                "duckdb has no warehouse"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_ad_hoc_command_when_checked_and_launched_then_the_worker_runs_the_resolved_selection(
    test_case: AdhocRunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 5 AS amount",
        warehouse_query="SELECT amount FROM orders",
        expected_status="success",
        expected_rows=[(5,)],
        files={
            "sql/models/customers.sql": (
                "MODEL (description 'Customers.', materialized table);\nSELECT 1 AS id\n"
            )
        }
        | {
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Build orders."\n'
                'select = "orders"\n' + test_case.job_settings
            )
        },
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        worker_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        scheduled: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert scheduled["status"] == test_case.expected_scheduled_status, worker.log.read_text()
        assert scheduled["status_reason"] != WAREHOUSE_REFUSAL, "published jobs are not refused"
        assert test_case.expected_worker_log in worker.log.read_text()
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        developer: dict[str, Any] = provision_person(
            tmp_path / "control", "create-principal", "orders-developer"
        )
        sessions: dict[str, tuple[str, str]] = {
            "admin": person_login(worker.api, admin["name"]),
            "developer": person_login(worker.api, developer["name"]),
        }
        assert person_request(
            worker.api,
            "/api/admin/roles",
            body={
                "principal_id": developer["principal_id"],
                "role": "developer",
                "location_id": worker.api.location_id,
                "target": "development",
            },
            session=sessions["admin"],
        ) == {"applied": True}
        session: tuple[str, str] = sessions[test_case.person]
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        audited: int = security_audit_rows(worker.control_store)
        check: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": test_case.command, "priority": 0},
            session=session,
        )
        assert (check["selection"], check["write_set"], check["error"], check["launchable"]) == (
            ["model:customers"],
            ["model:customers"],
            None,
            True,
        )
        assert [
            [permission["action"], permission["allowed"]] for permission in check["permissions"]
        ] == test_case.expected_permissions
        assert security_audit_rows(worker.control_store) == audited, "a dry run records nothing"
        with pytest.raises(HTTPError) as refused:
            person_request(
                worker.api,
                "/api/control/runs/adhoc",
                body=scope
                | {
                    "run_id": str(uuid4()),
                    "command": ["build", "--debug"],
                    "reason": "Try debug output",
                    "priority": 0,
                },
                session=session,
            )
        assert refused.value.code == 400
        assert "--debug is not available for ad-hoc runs" in refused.value.read().decode()
        run_id: str = str(uuid4())
        launch: dict[str, Any] = scope | {
            "run_id": run_id,
            "command": test_case.command,
            "reason": "Refresh customers",
            "priority": 0,
        }
        for expected_applied in [True, False]:
            assert person_request(
                worker.api, "/api/control/runs/adhoc", body=launch, session=session
            ) == {"applied": expected_applied}
        completed: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=run_id
        )
        assert completed["status"] == test_case.expected_status, worker.log.read_text()
        assert selected_nodes(worker.api, completed) == ["model:customers"]
        listed: list[dict[str, Any]] = person_read(
            worker.api,
            f"/api/control/locations/{worker.api.location_id}/targets/development/runs",
            session=session,
        )["runs"]
        assert {run["run_id"]: run["status_reason"] for run in listed}[run_id] == (
            test_case.expected_reason
        ), "the person sees why the run ended"
        assert (worker_statements(worker.control_store, run_id) > 0) == (
            test_case.expected_statements
        )
        assert duckdb_rows(
            worker.project / "warehouse.duckdb",
            "SELECT count(*) FROM information_schema.tables WHERE table_name='customers'",
        ) == [(test_case.expected_customers_tables,)]


SEED: list[str] = ["seed", "--select", "regions"]
BUILD: list[str] = ["build", "--select", "customers"]
CUSTOMERS_SQL: str = (
    "MODEL (description 'Customers.', materialized table, "
    "columns (id (type INTEGER, audits [not_null])));\n"
    'SELECT count(*)::INTEGER AS id FROM __seed("regions")\n'
)
SEEDS_YML: str = (
    "seeds:\n  - name: regions\n    description: Regions.\n    columns:\n"
    "      - name: region\n        type: {region_type}\n"
    "      - name: label\n        type: VARCHAR\n"
)
SOURCES_YML: str = (
    "sources:\n  - name: raw_orders\n    description: Raw orders\n"
    "    schema: main\n    table: {table}\n    freshness:\n"
    "      column: loaded_at\n    columns:\n"
    "      - name: loaded_at\n        type: TIMESTAMP\n"
)
CUSTOMERS_TEST: str = (
    'TEST (name "customers_have_ids");\n'
    "WITH __seed__regions AS (SELECT 'EU' AS region, 'Europe' AS label),\n"
    "__expected__customers AS (SELECT {expected} AS id)\n"
)
# Project Python is imported during discovery after the SQL and YAML were read, so once the test
# writes the flag, the final run's worker rewrites its checkout after verification, as a deploy
# landing mid-run would.
REWRITE_CHECKOUT: str = (
    "import json, pathlib\n"
    "root = pathlib.Path(__file__).resolve().parents[2]\n"
    "flag = root.parent / f'{root.name}_rewrite.json'\n"
    "if flag.exists():\n"
    "    for name, text in json.loads(flag.read_text()).items():\n"
    "        (root / name).write_text(text)\n"
)

LANDING_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[connections.landing]\nkind = "filesystem"\nroot = "landing"\n'
    '[targets.development]\nschema = "main"\n'
    "[pools]\n"
)
SHOP_LOAD: str = (
    "load:\n  name: shop\n  kind: files\n  connection: landing\n  path: orders/\n"
    "  format: csv\n  write_strategy: replace\n  table_name: shop__orders\n"
    "  depends_on: [asset:export_orders]\n"
    "sources:\n  - name: shop__orders\n    description: Orders\n"
)
# The asset writes the file the load reads, so the load finds it only when the asset ran first.
EXPORT_ORDERS: str = (
    "import pathlib\n\nfrom sqlbuild.assets import asset\n\n\n"
    "@asset()\n"
    "def export_orders(ctx):\n"
    '    """Export one order into the landing folder."""\n'
    "    project = next(\n"
    "        folder for folder in pathlib.Path(__file__).resolve().parents\n"
    "        if (folder / 'sqlbuild_project.toml').exists()\n"
    "    )\n"
    "    landing = project / 'landing' / 'orders'\n"
    "    landing.mkdir(parents=True, exist_ok=True)\n"
    "    (landing / '1.csv').write_text('id\\n7\\n8\\n')\n"
)

_ROUND_TRIP_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/loads/round_trip")
# The round-trip fixture's producers write into the landing folder beside the project directory.
ROUND_TRIP_PROJECT: str = (
    LANDING_PROJECT.replace('root = "landing"', 'root = "../landing"')
    + "[settings]\nallow_warehouse_round_trips = true\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocVerbTestCase(
            description="seed loads only the selected seeds, as verified",
            prerequisites=[],
            command=SEED,
            expected_selection=["seed:regions"],
            expected_run_nodes=[("seed:regions", "node", "success")],
            rewrites={"sql/seeds/seeds.yml": SEEDS_YML.format(region_type="INTEGER")},
        ),
        AdhocVerbTestCase(
            description="audit reports each verified audit and its node's worst result",
            prerequisites=[SEED, BUILD],
            command=["audit", "--select", "customers"],
            expected_selection=["model:customers"],
            expected_run_nodes=[
                ("audit:not_null:model:customers:id", "check", "success"),
                ("model:customers", "node", "success"),
            ],
            rewrites={"sql/models/customers.sql": CUSTOMERS_SQL.replace("not_null", "unique_x")},
        ),
        AdhocVerbTestCase(
            description="audit reports a singular audit under its own check",
            prerequisites=[SEED, BUILD],
            command=["audit", "--select", "customers"],
            expected_selection=["model:customers"],
            expected_run_nodes=[
                ("audit:customers_match_orders", "check", "success"),
                ("audit:not_null:model:customers:id", "check", "success"),
                ("model:customers", "node", "success"),
            ],
            files={
                "sql/audits/singular/customers_match_orders.sql": (
                    'AUDIT (name "customers_match_orders", severity error);\n'
                    'SELECT c.id FROM __ref("customers") c CROSS JOIN __ref("orders") o '
                    "WHERE c.id IS NULL\n"
                ),
            },
        ),
        AdhocVerbTestCase(
            description="test reports each verified SQL test and the model it tests",
            prerequisites=[],
            command=["test", "--select", "customers"],
            expected_selection=["model:customers"],
            expected_run_nodes=[
                ("model:customers", "node", "success"),
                ("sql_test:customers_have_ids", "check", "success"),
            ],
            rewrites={"tests/unit/test_customers.sql": CUSTOMERS_TEST.format(expected=2)},
        ),
        AdhocVerbTestCase(
            description="test: runs only the selected verified SQL test",
            prerequisites=[],
            command=["test", "--select", "test:customers_have_ids"],
            expected_selection=["sql_test:customers_have_ids"],
            expected_run_nodes=[("sql_test:customers_have_ids", "node", "success")],
            rewrites={"tests/unit/test_customers.sql": CUSTOMERS_TEST.format(expected=2)},
        ),
        AdhocVerbTestCase(
            description="build test: runs and reports only the selected verified SQL test",
            prerequisites=[],
            command=["build", "--select", "test:customers_have_ids"],
            expected_selection=["sql_test:customers_have_ids"],
            expected_run_nodes=[("sql_test:customers_have_ids", "node", "success")],
            rewrites={"tests/unit/test_customers.sql": CUSTOMERS_TEST.format(expected=2)},
        ),
        AdhocVerbTestCase(
            description="test of a model and its failing SQL test fails both",
            prerequisites=[],
            command=["test", "--select", "customers", "test:customers_have_ids"],
            expected_selection=["model:customers", "sql_test:customers_have_ids"],
            expected_run_nodes=[
                ("model:customers", "node", "failed"),
                ("sql_test:customers_have_ids", "node", "failed"),
            ],
            files={"tests/unit/test_customers.sql": CUSTOMERS_TEST.format(expected=2)},
            expected_status="failed",
        ),
        AdhocVerbTestCase(
            description="freshness observes the verified sources upstream of the selection",
            prerequisites=[],
            command=["freshness", "--select", "raw_orders"],
            expected_selection=["source:raw_orders"],
            expected_run_nodes=[("source:raw_orders", "node", "success")],
            rewrites={"sql/sources/raw.yml": SOURCES_YML.format(table="missing_orders")},
        ),
        AdhocVerbTestCase(
            description="a load's upstream runs the asset its depends_on names before it",
            prerequisites=[],
            command=["build", "--select", "+load:shop"],
            expected_selection=["asset:export_orders", "load:shop"],
            expected_run_nodes=[
                ("asset:export_orders", "node", "success"),
                ("load:shop", "node", "success"),
            ],
            files={
                "sqlbuild_project.toml": LANDING_PROJECT,
                "sql/sources/shop.yml": SHOP_LOAD,
                **node_module_files("python/nodes/orders_export.py", EXPORT_ORDERS),
            },
            warehouse_query="SELECT id FROM main.shop__orders",
            expected_warehouse_rows=[(7,), (8,)],
            expected_load_rows=[("load:shop", 2)],
        ),
        AdhocVerbTestCase(
            description="a load fed by Python reading SQL runs after it, then what reads the load",
            prerequisites=[],
            command=["build", "--select", "+order_summary"],
            expected_selection=[
                "asset:export_orders",
                "asset:publish_orders",
                "load:landed",
                "model:order_summary",
                "model:prepare_orders",
                "source:landed__orders",
            ],
            expected_run_nodes=[
                ("asset:export_orders", "node", "success"),
                ("asset:publish_orders", "node", "success"),
                ("load:landed", "node", "success"),
                ("model:order_summary", "node", "success"),
                ("model:prepare_orders", "node", "success"),
                ("source:landed__orders", "node", "success"),
            ],
            files={
                "sqlbuild_project.toml": ROUND_TRIP_PROJECT,
                "sql/sources/landed_orders.yml": (
                    _ROUND_TRIP_FIXTURE / "landed_orders.yml"
                ).read_text(),
                **{
                    f"sql/models/{name}.sql": (_ROUND_TRIP_FIXTURE / f"{name}.sql").read_text()
                    for name in ("prepare_orders", "order_summary")
                },
                **{
                    f"python/nodes/{name}/asset.py": (
                        _ROUND_TRIP_FIXTURE / f"{name}.py"
                    ).read_text()
                    for name in ("export_orders", "publish_orders")
                },
            },
            warehouse_query="SELECT id FROM main.order_summary",
            expected_warehouse_rows=[(42,)],
            expected_load_rows=[("load:landed", 1)],
        ),
        AdhocVerbTestCase(
            description="a refused test run leaves its unchecked node not run",
            prerequisites=[],
            command=["test", "--select", "customers", "--warehouse", "ANALYST_XS"],
            expected_selection=["model:customers"],
            expected_run_nodes=[("model:customers", "node", "not_run")],
            expected_status="failed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_ad_hoc_verb_when_the_checkout_changes_after_verification_then_the_worker_runs_the_verified_project(
    test_case: AdhocVerbTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 5 AS amount",
        warehouse_query="SELECT amount FROM orders",
        expected_status="success",
        expected_rows=[(5,)],
        files={
            "sql/models/customers.sql": CUSTOMERS_SQL,
            "tests/unit/test_customers.sql": CUSTOMERS_TEST.format(expected=1),
            "sql/seeds/regions.csv": "region,label\nEU,Europe\n",
            "sql/seeds/seeds.yml": SEEDS_YML.format(region_type="VARCHAR"),
            "sql/sources/raw.yml": SOURCES_YML.format(table="raw_orders"),
            **node_module_files("python/nodes/rewrite_checkout.py", REWRITE_CHECKOUT),
        }
        | test_case.files,
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        worker_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        _ = wait_for_run(worker.api, worker.process, worker.log, job_key="annual_orders_job")
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        _ = duckdb_rows(
            worker.project / "warehouse.duckdb",
            "CREATE TABLE raw_orders AS SELECT now() AS loaded_at",
        )

        def launch(command: list[str]) -> tuple[dict[str, Any], str, dict[str, Any]]:
            check: dict[str, Any] = person_request(
                worker.api,
                "/api/control/runs/adhoc/check",
                body=scope | {"command": command, "priority": 0},
                session=session,
            )
            assert (check["error"], check["launchable"]) == (None, True), command
            run_id: str = str(uuid4())
            assert person_request(
                worker.api,
                "/api/control/runs/adhoc",
                body=scope
                | {"run_id": run_id, "command": command, "reason": "Check verbs", "priority": 0},
                session=session,
            ) == {"applied": True}
            return (
                check,
                run_id,
                wait_for_run(worker.api, worker.process, worker.log, run_id=run_id),
            )

        for command in test_case.prerequisites:
            assert launch(command)[2]["status"] == "success", (command, worker.log.read_text())
        _ = (worker.project.parent / f"{worker.project.name}_rewrite.json").write_text(
            json.dumps(test_case.rewrites)
        )
        check, run_id, completed = launch(test_case.command)
        assert completed["status"] == test_case.expected_status, worker.log.read_text()
        assert check["selection"] == test_case.expected_selection
        assert (
            sqlite_rows(
                worker.control_store,
                "SELECT node_key, kind, status FROM sqb_run_nodes "
                f"WHERE run_id = '{run_id}' ORDER BY node_key",
            )
            == test_case.expected_run_nodes
        )
        load_rows: str = "node_key LIKE 'load:%' ORDER BY node_key"
        assert (
            sqlite_rows(
                worker.control_store,
                "SELECT node_key, rows_affected FROM sqb_run_nodes "
                f"WHERE run_id = '{run_id}' AND kind = 'node' AND {load_rows}",
            )
            == test_case.expected_load_rows
        )
        assert (
            sqlite_rows(
                worker.control_store,
                "SELECT node_key, rows_affected FROM (SELECT "
                "json_extract(payload, '$.change.change.node_key') AS node_key, "
                "json_extract(payload, '$.change.change.rows_affected') AS rows_affected "
                "FROM recall_events WHERE event_type = 'run_node_finished' "
                f"AND json_extract(payload, '$.change.run_id') = '{run_id}') WHERE {load_rows}",
            )
            == test_case.expected_load_rows
        )
        for name, text in test_case.rewrites.items():
            assert (worker.project / name).read_text() == text, "the checkout changed under the run"
        assert (
            duckdb_rows(worker.project / "warehouse.duckdb", test_case.warehouse_query)
            == test_case.expected_warehouse_rows
        )


INVENTORY_TABLES: str = (
    "SELECT count(*) FROM information_schema.tables WHERE table_name='raw_inventory'"
)


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocLoadVarsTestCase(
            description="a developer's plain build of a managed source loads it under run.adhoc",
            person="developer",
            command=["build", "--select", "raw_inventory"],
            expected_permissions=[["run.adhoc", True]],
            expected_refusal=None,
            expected_inventory_tables=1,
        ),
        AdhocLoadVarsTestCase(
            description="a developer may not load on request",
            person="developer",
            command=["load", "--select", "raw_inventory"],
            expected_permissions=[["run.adhoc", True], ["run.load", False]],
            expected_refusal=403,
            expected_inventory_tables=0,
        ),
        AdhocLoadVarsTestCase(
            description="a developer may not reload",
            person="developer",
            command=["build", "--select", "raw_inventory", "--reload"],
            expected_permissions=[["run.adhoc", True], ["run.load", False]],
            expected_refusal=403,
            expected_inventory_tables=0,
        ),
        AdhocLoadVarsTestCase(
            description="an admin's load runs only the selected source's loader",
            person="admin",
            command=["load", "--select", "raw_inventory"],
            expected_permissions=[["run.adhoc", True], ["run.load", True]],
            expected_refusal=None,
            expected_inventory_tables=1,
        ),
        AdhocLoadVarsTestCase(
            description="an admin's load with a cursor window refuses a loader without a cursor",
            person="admin",
            command=[
                "load",
                "--select",
                "raw_inventory",
                "--start-cursor-int",
                "1",
                "--end-cursor-int",
                "2",
            ],
            expected_permissions=[
                ["run.adhoc", True],
                ["run.rewrite_history", True],
                ["run.load", True],
            ],
            expected_refusal=None,
            expected_inventory_tables=0,
            expected_status="failed",
            expected_reason="loader 'raw_inventory' declares no cursor_column",
        ),
        AdhocLoadVarsTestCase(
            description="a build with a cursor window that no selected node takes is refused",
            person="admin",
            command=[
                "build",
                "--select",
                "raw_inventory",
                "--start-cursor-int",
                "1",
                "--end-cursor-int",
                "2",
            ],
            expected_permissions=[["run.adhoc", True], ["run.rewrite_history", True]],
            expected_refusal=None,
            expected_inventory_tables=0,
            expected_status="failed",
            expected_reason="no selected node uses a cursor",
        ),
        AdhocLoadVarsTestCase(
            description="a developer may not set variables",
            person="developer",
            command=["build", "--select", "daily_customers", "--vars", '{"day": 7}'],
            expected_permissions=[["run.adhoc", True], ["run.vars", False]],
            expected_refusal=403,
            expected_inventory_tables=0,
        ),
        AdhocLoadVarsTestCase(
            description="an admin's variables compile on the worker and their hashes are recorded",
            person="admin",
            command=["build", "--select", "daily_customers", "--vars", '{"day": 7}'],
            expected_permissions=[["run.adhoc", True], ["run.vars", True]],
            expected_refusal=None,
            expected_inventory_tables=0,
            day_query="SELECT day FROM daily_customers",
            expected_day_rows=[(7,)],
            expected_compiled=[True],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_ad_hoc_loads_and_variables_when_launched_then_only_permitted_people_run_them(
    test_case: AdhocLoadVarsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 5 AS amount",
        warehouse_query="SELECT amount FROM orders",
        expected_status="success",
        expected_rows=[(5,)],
        files=LOADED_ORDER_FILES
        | {
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
                "[vars]\nday = 0\n"
            ),
            "sql/models/daily_customers.sql": (
                "MODEL (description 'Customers of one day.', materialized table);\n"
                "SELECT @@day AS day\n"
            ),
        },
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        worker_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        scheduled: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert scheduled["status"] == "success", worker.log.read_text()
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        developer: dict[str, Any] = provision_person(
            tmp_path / "control", "create-principal", "orders-developer"
        )
        sessions: dict[str, tuple[str, str]] = {
            "admin": person_login(worker.api, admin["name"]),
            "developer": person_login(worker.api, developer["name"]),
        }
        assert person_request(
            worker.api,
            "/api/admin/roles",
            body={
                "principal_id": developer["principal_id"],
                "role": "developer",
                "location_id": worker.api.location_id,
                "target": "development",
            },
            session=sessions["admin"],
        ) == {"applied": True}
        session: tuple[str, str] = sessions[test_case.person]
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        check: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": test_case.command, "priority": 0},
            session=session,
        )
        assert [
            [permission["action"], permission["allowed"]] for permission in check["permissions"]
        ] == test_case.expected_permissions
        run_id: str = str(uuid4())
        launch: dict[str, Any] = scope | {
            "run_id": run_id,
            "command": test_case.command,
            "reason": "Load or compile on request",
            "priority": 0,
        }
        try:
            refusal: int | None = None
            assert person_request(
                worker.api, "/api/control/runs/adhoc", body=launch, session=session
            ) == {"applied": True}
            completed: dict[str, Any] = wait_for_run(
                worker.api, worker.process, worker.log, run_id=run_id
            )
            assert completed["status"] == test_case.expected_status, worker.log.read_text()
            assert test_case.expected_reason in worker.log.read_text()
        except HTTPError as error:
            refusal = error.code
        assert refusal == test_case.expected_refusal
        assert duckdb_rows(worker.project / "warehouse.duckdb", INVENTORY_TABLES) == [
            (test_case.expected_inventory_tables,)
        ]
        assert (
            duckdb_rows(worker.project / "warehouse.duckdb", test_case.day_query)
            == test_case.expected_day_rows
        )
        compiled: list[tuple[Any, ...]] = sqlite_rows(
            worker.control_store,
            "SELECT json_extract(payload, '$.change.change.node_hashes.\"model:daily_customers\"'), "
            "(SELECT node_hash FROM sqb_snapshot_nodes WHERE node_key='model:daily_customers' "
            "LIMIT 1) FROM recall_events "
            f"WHERE event_type='run_compiled' AND run_id='{run_id}'",
        )
        assert [hashes[0] != hashes[1] for hashes in compiled] == test_case.expected_compiled, (
            "the worker records the hash its variables compiled, not the published one"
        )


EDGE_ORCHESTRATION: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
EDGE_AUDIT_GATES: Path = Path("benchmarks/duckshop/edge_cases/cross_table_audit_gates")
AUDIT_CHECK: str = "audit:orders_have_customers"


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocInheritedWindowTestCase(
            description="failed: rebuilds a windowed build's failed model without a cursor, "
            "with an option that keeps it from being an exact rerun",
            window=["--start-cursor-int", "3", "--end-cursor-int", "6"],
            rebuild_options=["--concurrency", "2"],
            expected_flag=1,
        ),
        AdhocInheritedWindowTestCase(
            description="failed: with the build's own window typed back, as a rerun from the UI "
            "types it, rebuilds the failed model without a cursor",
            window=["--start-cursor-int", "3", "--end-cursor-int", "6"],
            rebuild_options=["--start-cursor-int", "3", "--end-cursor-int", "6"],
            expected_flag=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_windowed_build_whose_model_without_cursor_failed_when_rebuilding_its_failures_then_it_runs(
    test_case: AdhocInheritedWindowTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT total, flag FROM order_totals",
        expected_status="success",
        expected_rows=[],
        default_job_files={},
        files={
            "sql/sources/raw.yml": (
                EDGE_ORCHESTRATION / "backfill_checked_sources.yml"
            ).read_text(),
            "sql/models/orders.sql": (EDGE_ORCHESTRATION / "backfill_integer.sql").read_text(),
            "sql/models/order_totals.sql": (
                EDGE_ORCHESTRATION / "backfill_checked_totals.sql"
            ).read_text(),
        },
        warehouse_setup=windowed_totals_warehouse,
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        worker_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}

        def launched(command: list[str]) -> tuple[str, dict[str, Any]]:
            run_id: str = str(uuid4())
            body: dict[str, Any] = scope | {
                "run_id": run_id,
                "command": command,
                "reason": "Backfill orders, then rebuild what failed",
                "priority": 0,
            }
            assert person_request(
                worker.api, "/api/control/runs/adhoc", body=body, session=session
            ) == {"applied": True}
            return run_id, wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)

        backfill_id, backfill = launched(["build", *test_case.window])
        _ = duckdb_rows(
            worker.project / "warehouse.duckdb",
            f"UPDATE order_flags SET flag = '{test_case.expected_flag}'",
        )
        rebuild_id, rebuild = launched(
            ["build", "--select", f"failed:{backfill_id}", *test_case.rebuild_options]
        )

        assert (backfill["status"], rebuild["status"]) == ("failed", "success"), (
            worker.log.read_text()
        )
        orders_total: list[tuple[Any, ...]] = duckdb_rows(
            worker.project / "warehouse.duckdb", "SELECT sum(amount) FROM orders"
        )
        assert duckdb_rows(worker.project / "warehouse.duckdb", worker_case.warehouse_query) == [
            (orders_total[0][0], test_case.expected_flag)
        ]
        [origin] = sqlite_rows(
            worker.control_store,
            f"SELECT json_extract(request_json, '$.origin') FROM sqb_runs WHERE run_id='{rebuild_id}'",
        )
        assert origin == ("manual",), "the rebuild runs as a person's build, not a rerun"


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocAuditGateRerunTestCase(
            description="failed:, audit: and a model with the audit each run the audit once",
            reruns=(
                ("build", "--select", "failed:{build}"),
                ("build", "--select", "audit:orders_have_customers"),
                ("build", "--select", "customer_ltv", "audit:orders_have_customers"),
            ),
            expected_build=(
                "failed",
                [
                    (AUDIT_CHECK, "check", "failed"),
                    ("model:customer_ltv", "node", "skipped"),
                    ("model:customers", "node", "success"),
                    ("model:ltv_report", "node", "skipped"),
                    ("model:order_summary", "node", "success"),
                    ("model:orders", "node", "success"),
                ],
                1,
            ),
            expected_reruns=[
                ("failed", [(AUDIT_CHECK, "check", "failed")], 2),
                ("failed", [(AUDIT_CHECK, "check", "failed")], 3),
                (
                    "failed",
                    [(AUDIT_CHECK, "check", "failed"), ("model:customer_ltv", "node", "skipped")],
                    4,
                ),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_whose_cross_table_audit_failed_when_rerunning_it_then_the_audit_runs_once_as_a_check(
    test_case: AdhocAuditGateRerunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="failed",
        expected_rows=[],
        default_job_files={},
        files={
            str(path.relative_to(EDGE_AUDIT_GATES)): path.read_text(encoding="utf-8")
            for path in sorted(EDGE_AUDIT_GATES.glob("sql/**/*.sql"))
        },
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        worker_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}

        def launched(command: list[str]) -> tuple[str, tuple[str, list[tuple[Any, ...]], int]]:
            run_id: str = str(uuid4())
            body: dict[str, Any] = scope | {
                "run_id": run_id,
                "command": command,
                "reason": "Build, then rerun the audit that held models back",
                "priority": 0,
            }
            assert person_request(
                worker.api, "/api/control/runs/adhoc", body=body, session=session
            ) == {"applied": True}
            status: str = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)[
                "status"
            ]
            rows: list[tuple[Any, ...]] = sqlite_rows(
                worker.control_store,
                "SELECT node_key, kind, status FROM sqb_run_nodes "
                f"WHERE run_id = '{run_id}' ORDER BY node_key",
            )
            [(audited,)] = duckdb_rows(
                worker.project / "warehouse.duckdb",
                "SELECT count(*) FROM _sqlbuild_audit_results "
                "WHERE audit_name = 'orders_have_customers'",
            )
            return run_id, (status, rows, audited)

        build_id, build = launched(["build"])
        reruns: list[tuple[str, list[tuple[Any, ...]], int]] = []
        for command in test_case.reruns:
            reruns.append(launched([part.format(build=build_id) for part in command])[1])

        assert build == test_case.expected_build, worker.log.read_text()
        assert reruns == test_case.expected_reruns, worker.log.read_text()
