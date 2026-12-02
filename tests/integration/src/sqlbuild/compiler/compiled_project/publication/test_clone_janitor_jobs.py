"""A scheduled clone or janitor job runs on a real server and worker, and each object it touches is a run node with what was done to it."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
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


def _production(database: Path) -> None:
    """Production built `orders`, but `order_totals` exists there only as a view."""
    with duckdb.connect(str(database)) as warehouse:
        warehouse.execute("CREATE SCHEMA prod")
        warehouse.execute("CREATE TABLE prod.orders AS SELECT 7 AS amount")
        warehouse.execute("CREATE VIEW prod.order_totals AS SELECT 7 AS amount")


def _leftover(database: Path) -> None:
    """A relation in the project's schema that the project does not build."""
    with duckdb.connect(str(database)) as warehouse:
        warehouse.execute("CREATE TABLE main.old_orders AS SELECT 1 AS amount")


_CLONE: WorkerExecutionTestCase = WorkerExecutionTestCase(
    description="a clone job copies what production built and fails a view it cannot copy",
    model_sql="SELECT 1 AS amount",
    warehouse_query="SELECT amount FROM main.orders",
    expected_status="failed",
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
    warehouse_setup=_production,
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
    warehouse_setup=_leftover,
)


@pytest.mark.parametrize(
    ("test_case", "expected_nodes"),
    [
        (
            _CLONE,
            {
                "model:orders": ("success", "copied", None),
                "model:order_totals": ("failed", "failed", "is a view in the origin target"),
            },
        ),
        (_JANITOR, {"relation:main.old_orders": ("success", "archived", None)}),
    ],
    ids=lambda value: value.description if isinstance(value, WorkerExecutionTestCase) else "",
)
def test_given_a_scheduled_clone_or_janitor_job_when_it_runs_then_each_object_is_a_node_with_its_action(
    test_case: WorkerExecutionTestCase,
    expected_nodes: dict[str, tuple[str, str, str | None]],
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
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
        with sqlite3.connect(worker.control_store) as control:
            # A node's error text is in the finishing fact its row points at.
            errors: dict[str, str] = {
                key: payload
                for key, payload in control.execute(
                    "SELECT n.node_key, e.payload FROM sqb_run_nodes n "
                    "JOIN recall_events e ON e.storage_id = n.finished_storage_id "
                    "WHERE n.run_id = ? AND n.status = 'failed'",
                    (run["run_id"],),
                ).fetchall()
            }

    assert run["status"] == test_case.expected_status, log
    listed: dict[str, tuple[str, str | None]] = {
        node["node_key"]: (node["status"], node["action"]) for node in nodes
    }
    assert listed == {
        key: (status, action) for key, (status, action, _) in expected_nodes.items()
    }, log
    for key, (_, _, fragment) in expected_nodes.items():
        if fragment is not None:
            assert fragment in errors.get(key, ""), f"{key}: {errors}"
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert warehouse.execute(test_case.warehouse_query).fetchall() == test_case.expected_rows
