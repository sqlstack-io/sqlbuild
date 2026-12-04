"""A scheduled clone or janitor job runs on a real server and worker, and each object it touches is a run node with what was done to it."""

from __future__ import annotations

import json
from dataclasses import replace
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen
from uuid import uuid4

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    AdhocCloneTestCase,
    AdhocJanitorBoundTestCase,
    CloneJanitorJobTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_query,
    scheduled_worker,
    wait_for_run,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_attempt,
    person_login,
    person_read,
    person_request,
    provision_person,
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
            'select = "orders order_totals"\n'
            + _SCHEDULE
            + '\n[clone]\nfrom = "production"\nconcurrency = 2\n'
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


_ARCHIVED_OLD_ORDERS: str = (
    "SELECT count(*) FROM duckdb_tables() WHERE schema_name = 'main' "
    "AND table_name LIKE '_sqb_archive__%__old_orders'"
)
_JANITOR_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[targets.development]\nschema = "main"\n'
    "[janitor]\nenabled = true\ndelete_tracked_only = false\n"
)
_STALE_ORDERS: WorkerExecutionTestCase = WorkerExecutionTestCase(
    description="a target holding a table the project no longer builds",
    model_sql="SELECT 1 AS amount",
    warehouse_query=_ARCHIVED_OLD_ORDERS,
    expected_status="success",
    expected_rows=[(0,)],
    files={"sqlbuild_project.toml": _JANITOR_PROJECT},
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
            description="a clone job's unmanaged upstream source is not one of its nodes",
            worker=_CLONE_WITH_SOURCE,
            expected_nodes={"model:orders": ("success", "copied")},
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
        reports: list[tuple[str, str]] = [
            (event_type, json.loads(payload)["change"]["change"]["node_key"])
            for event_type, payload in control_query(
                f"sqlite://{worker.control_store}",
                "SELECT event_type, payload FROM recall_events WHERE run_id=? "
                "AND event_type IN ('run_node_started','run_node_finished') ORDER BY storage_id",
                run["run_id"],
            )
        ]

    assert run["status"] == test_case.worker.expected_status, f"{test_case.description}: {log}"
    listed: dict[str, tuple[str, str | None]] = {
        node["node_key"]: (node["status"], node["action"]) for node in nodes
    }
    assert listed == test_case.expected_nodes, f"{test_case.description}: {log}"
    assert (
        [reports.count(("run_node_started", key)) for key in listed],
        [
            reports.index(("run_node_started", key)) < reports.index(("run_node_finished", key))
            for key in listed
        ],
    ) == ([1] * len(listed), [True] * len(listed)), f"{test_case.description}: {reports}"
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert (
            warehouse.execute(test_case.worker.warehouse_query).fetchall()
            == test_case.worker.expected_rows
        ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocCloneTestCase(
            description="an admin reclones a clone run's nodes and dry-runs the janitor",
            worker=_CLONE,
            expected_selection=["model:order_totals", "model:orders"],
            expected_permissions=[["run.adhoc", True], ["run.clone", True]],
            expected_clone_note="Planned from the published version; relations missing from the origin show when it runs.",
            expected_janitor_note=(
                "Finds what to clean up when it runs. To preview it, run `sqb janitor` on this "
                "target: it shows the plan and asks before changing anything."
            ),
            expected_nodes={
                "model:orders": ("success", "copied"),
                "model:order_totals": ("success", "copied"),
            },
        ),
        AdhocCloneTestCase(
            description="an admin reclones only what a clone run failed to replace",
            worker=replace(
                _CLONE,
                warehouse_setup=lambda path: (
                    duckdb.connect(str(path))
                    .execute(
                        "CREATE SCHEMA prod; CREATE TABLE prod.orders AS SELECT 7 AS amount; "
                        "CREATE TABLE prod.order_totals AS SELECT 7 AS amount; "
                        "CREATE VIEW main.order_totals AS SELECT 1 AS amount"
                    )
                    .close()
                ),
            ),
            selector="failed",
            expected_selection=["model:order_totals"],
            expected_permissions=[["run.adhoc", True], ["run.clone", True]],
            expected_clone_note="Planned from the published version; relations missing from the origin show when it runs.",
            expected_janitor_note=(
                "Finds what to clean up when it runs. To preview it, run `sqb janitor` on this "
                "target: it shows the plan and asks before changing anything."
            ),
            expected_run_status="failed",
            expected_nodes={"model:order_totals": ("failed", "failed")},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clone_run_when_an_admin_reclones_it_ad_hoc_then_the_check_and_the_run_name_each_relation(
    test_case: AdhocCloneTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        scheduled: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        command: list[str] = [
            "clone",
            "--from",
            "production",
            "--select",
            f"{test_case.selector}:{scheduled['run_id']}",
        ]
        check: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": command, "priority": 0},
            session=session,
        )
        janitor: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": ["janitor"], "priority": 0},
            session=session,
        )
        run_id: str = str(uuid4())
        launched: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc",
            body=scope
            | {"run_id": run_id, "command": command, "reason": "Copy again", "priority": 0},
            session=session,
        )
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        nodes: list[dict[str, Any]] = person_read(
            worker.api,
            f"/api/control/locations/{worker.api.location_id}/targets/development/runs/{run_id}/nodes",
            session=session,
        )
        log: str = worker.log.read_text()

    assert (check["selection"], check["error"], check["note"]) == (
        test_case.expected_selection,
        None,
        test_case.expected_clone_note,
    ), f"{test_case.description}: {check}"
    assert [
        [permission["action"], permission["allowed"]] for permission in check["permissions"]
    ] == test_case.expected_permissions, test_case.description
    assert (janitor["selection"], janitor["note"]) == ([], test_case.expected_janitor_note), (
        f"{test_case.description}: {janitor}"
    )
    assert launched == {"applied": True}, test_case.description
    assert run["status"] == test_case.expected_run_status, f"{test_case.description}: {log}"
    assert {node["node_key"]: (node["status"], node["action"]) for node in nodes} == (
        test_case.expected_nodes
    ), f"{test_case.description}: {log}"


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocJanitorBoundTestCase(
            description="fewer retention days than the project's are refused before the warehouse is touched",
            worker=replace(
                _STALE_ORDERS,
                files={"sqlbuild_project.toml": _JANITOR_PROJECT + "retention_days = 5\n"},
            ),
            command=["janitor", "--retention-days", "0"],
            expected_error=(
                "--retention-days 0 keeps fewer days than the project's [janitor] retention_days "
                "of 5; an ad-hoc janitor can only keep more, so change retention_days in the "
                "project to clean up sooner"
            ),
            expected_archived=0,
        ),
        AdhocJanitorBoundTestCase(
            description="fewer state-history versions than the project's default are refused",
            worker=_STALE_ORDERS,
            command=["janitor", "--direct-state-history-versions", "3"],
            expected_error=(
                "--direct-state-history-versions 3 keeps fewer versions than the project's "
                "[janitor] direct_state_history_versions of 20; an ad-hoc janitor can only keep "
                "more, so change direct_state_history_versions in the project to clean up sooner"
            ),
            expected_archived=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_ad_hoc_janitor_stricter_than_the_project_when_checked_and_launched_then_both_refuse_it(
    test_case: AdhocJanitorBoundTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        wait_for_run(worker.api, worker.process, worker.log, job_key="annual_orders_job")
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        project: Path = worker.project
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        check: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": test_case.command, "priority": 0},
            session=session,
        )
        launched: tuple[int, Any] = person_attempt(
            worker.api,
            "/api/control/runs/adhoc",
            body=scope
            | {
                "run_id": str(uuid4()),
                "command": test_case.command,
                "reason": "Clean up",
                "priority": 0,
            },
            session=session,
        )
    with duckdb.connect(str(project / "warehouse.duckdb"), read_only=True) as warehouse:
        archived: int = warehouse.execute(_ARCHIVED_OLD_ORDERS).fetchall()[0][0]
        stale: list[tuple[int]] = warehouse.execute("SELECT amount FROM main.old_orders").fetchall()

    assert (check["error"], check["launchable"]) == (test_case.expected_error, False), (
        f"{test_case.description}: {check}"
    )
    assert launched == (400, {"error": test_case.expected_error}), test_case.description
    assert (archived, stale) == (test_case.expected_archived, [(1,)]), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocJanitorBoundTestCase(
            description="the project's own retention runs and archives the stale table",
            worker=replace(
                _STALE_ORDERS,
                files={"sqlbuild_project.toml": _JANITOR_PROJECT + "retention_days = 0\n"},
            ),
            command=["janitor", "--retention-days", "0"],
            expected_error=None,
            expected_archived=1,
        ),
        AdhocJanitorBoundTestCase(
            description="more retention days than the project's run and keep the stale table",
            worker=replace(
                _STALE_ORDERS,
                files={"sqlbuild_project.toml": _JANITOR_PROJECT + "retention_days = 0\n"},
            ),
            command=["janitor", "--retention-days", "30"],
            expected_error=None,
            expected_archived=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_ad_hoc_janitor_as_strict_as_the_project_or_gentler_when_launched_then_it_runs_with_its_retention(
    test_case: AdhocJanitorBoundTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        wait_for_run(worker.api, worker.process, worker.log, job_key="annual_orders_job")
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        project: Path = worker.project
        scope: dict[str, Any] = {"location_id": worker.api.location_id, "target": "development"}
        check: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc/check",
            body=scope | {"command": test_case.command, "priority": 0},
            session=session,
        )
        run_id: str = str(uuid4())
        launched: dict[str, Any] = person_request(
            worker.api,
            "/api/control/runs/adhoc",
            body=scope
            | {"run_id": run_id, "command": test_case.command, "reason": "Clean up", "priority": 0},
            session=session,
        )
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        log: str = worker.log.read_text()
    with duckdb.connect(str(project / "warehouse.duckdb"), read_only=True) as warehouse:
        archived: int = warehouse.execute(_ARCHIVED_OLD_ORDERS).fetchall()[0][0]

    assert (check["error"], check["launchable"]) == (None, True), (
        f"{test_case.description}: {check}"
    )
    assert launched == {"applied": True}, test_case.description
    assert (run["status"], archived) == ("success", test_case.expected_archived), (
        f"{test_case.description}: {log}"
    )
