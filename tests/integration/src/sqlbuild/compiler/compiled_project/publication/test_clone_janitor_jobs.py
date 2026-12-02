"""A scheduled clone or janitor job runs on a real server and worker, and each object it touches is a run node with what was done to it."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CloneJanitorJobTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    scheduled_worker,
    wait_for_run,
)

_SCHEDULE: str = (
    'schedule = { cron = "0 0 * * *", timezone = "UTC", starts_at = "2000-01-01T00:00:00Z" }\n'
)
_TARGETS: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[targets.development]\nschema = "main"\n'
    "[targets.development.clone]\nallow_as_clone_destination = true\n"
    '[targets.production]\nschema = "prod"\n'
    "[targets.production.clone]\nallow_as_clone_origin = true\n"
)


_CLONE: WorkerExecutionTestCase = WorkerExecutionTestCase(
    description="a clone job copies what production built, a view's data too where the warehouse copies",
    model_sql="SELECT 1 AS amount",
    warehouse_query="SELECT amount FROM main.order_totals",
    expected_status="success",
    expected_rows=[(7,)],
    files={
        "sqlbuild_project.toml": _TARGETS,
        "sql/models/order_totals.sql": (
            "MODEL (description 'Order totals.', materialized table);\n"
            'SELECT amount FROM __ref("orders")\n'
        ),
    },
    default_job_files={
        "orchestration/jobs/annual_orders_job.toml": (
            'name = "annual_orders_job"\ndescription = "Copy orders from production."\n'
            'select = "orders order_totals"\n' + _SCHEDULE + '\n[clone]\nfrom = "production"\n'
        ),
    },
    warehouse_setup=lambda path: (
        duckdb.connect(str(path))
        .execute(
            "CREATE SCHEMA prod; CREATE TABLE prod.orders AS SELECT 7 AS amount; "
            "CREATE VIEW prod.order_totals AS SELECT 7 AS amount"
        )
        .close()
    ),
)
_CLONE_WITH_SOURCE: WorkerExecutionTestCase = WorkerExecutionTestCase(
    description="a clone job selecting an unmanaged upstream source copies only the model",
    model_sql='SELECT order_id AS amount FROM __source("raw_orders")',
    warehouse_query="SELECT amount FROM main.orders",
    expected_status="success",
    expected_rows=[(7,)],
    files={
        "sqlbuild_project.toml": _TARGETS,
        "sql/sources/raw_orders.yml": Path(
            "benchmarks/duckshop/edge_cases/orchestration/source_orders.yml"
        ).read_text(),
    },
    default_job_files={
        "orchestration/jobs/annual_orders_job.toml": (
            'name = "annual_orders_job"\ndescription = "Copy orders from production."\n'
            'select = "+orders"\n' + _SCHEDULE + '\n[clone]\nfrom = "production"\n'
        ),
    },
    warehouse_setup=lambda path: (
        duckdb.connect(str(path))
        .execute("CREATE SCHEMA prod; CREATE TABLE prod.orders AS SELECT 7 AS amount")
        .close()
    ),
)
_JANITOR: WorkerExecutionTestCase = WorkerExecutionTestCase(
    description="a janitor job archives what the project no longer builds",
    model_sql="SELECT 1 AS amount",
    warehouse_query=(
        "SELECT count(*) FROM duckdb_tables() WHERE schema_name = 'main' "
        "AND table_name LIKE '_sqb_archive__%__old_orders'"
    ),
    expected_status="success",
    expected_rows=[(1,)],
    files={
        "sqlbuild_project.toml": (
            'name = "orders"\nadapter = "duckdb"\n'
            '[connections.local]\ndatabase = "warehouse.duckdb"\n'
            '[targets.development]\nschema = "main"\n'
            "[janitor]\nenabled = true\ndelete_tracked_only = false\n"
        ),
    },
    default_job_files={
        "orchestration/jobs/annual_orders_job.toml": (
            'name = "annual_orders_job"\ndescription = "Clean up."\n'
            + _SCHEDULE
            + "\n[janitor]\nretention_days = 0\n"
        ),
    },
    warehouse_setup=lambda path: (
        duckdb.connect(str(path))
        .execute("CREATE TABLE main.old_orders AS SELECT 1 AS amount")
        .close()
    ),
)


@pytest.mark.parametrize(
    "test_case",
    [
        CloneJanitorJobTestCase(
            description="a clone job copies what production built, a view's data too where the warehouse copies",
            worker=_CLONE,
            expected_nodes={
                "model:orders": ("success", "copied"),
                "model:order_totals": ("success", "copied"),
            },
        ),
        CloneJanitorJobTestCase(
            description="a clone job's unmanaged upstream source needs no copy",
            worker=_CLONE_WITH_SOURCE,
            expected_nodes={
                "model:orders": ("success", "copied"),
                "source:raw_orders": ("success", None),
            },
        ),
        CloneJanitorJobTestCase(
            description="a janitor job archives what the project no longer builds",
            worker=_JANITOR,
            expected_nodes={"relation:main.old_orders": ("success", "archived")},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_scheduled_clone_or_janitor_job_when_it_runs_then_each_object_is_a_node_with_its_action(
    test_case: CloneJanitorJobTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case.worker) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        runs_url: str = (
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs"
        )
        request: Request = Request(
            f"{runs_url}/{run['run_id']}/nodes",
            headers={"Authorization": f"Bearer {worker.api.bearer}"},
        )
        with urlopen(request, timeout=5) as response:
            nodes: list[dict[str, Any]] = json.load(response)
        log: str = worker.log.read_text()

    assert run["status"] == test_case.worker.expected_status, f"{test_case.description}: {log}"
    listed: dict[str, tuple[str, str | None]] = {
        node["node_key"]: (node["status"], node["action"]) for node in nodes
    }
    assert listed == test_case.expected_nodes, f"{test_case.description}: {log}"
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert (
            warehouse.execute(test_case.worker.warehouse_query).fetchall()
            == test_case.worker.expected_rows
        ), test_case.description
