"""A clone or janitor job runs on a real server and worker, and each object it touches is a run node with what was done to it."""

from __future__ import annotations

import json
from contextlib import nullcontext
from dataclasses import replace
from datetime import datetime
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
    CloneJanitorPlanTestCase,
    CopyPreviewTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    bearer_headers,
    hold_write_lock,
    moved_views,
    plan_document,
    plan_nodes,
    scheduled_worker,
    signed_in_admin,
    wait_for_run,
    wait_for_table_sync,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_attempt,
    person_login,
    person_read,
    person_request,
    provision_person,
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
            '\n[clone]\nfrom = "production"\nconcurrency = 2\n'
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
            'select = "+orders"\n\n[clone]\nfrom = "production"\n'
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
            "\n[janitor]\nretention_days = 0\n"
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


_ORDER_TOTALS_COPIED: str = "SELECT count(*) FROM duckdb_tables() WHERE schema_name = 'main' AND table_name = 'order_totals'"
# The clone project with a job that builds `orders` alone, so nothing has copied `order_totals` yet.
_CLONE_ORIGIN: WorkerExecutionTestCase = replace(
    _CLONE,
    default_job_files={
        "orchestration/jobs/annual_orders_job.toml": (
            'name = "annual_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
        ),
    },
    warehouse_query=_ORDER_TOTALS_COPIED,
)
_CLONE_COMMAND: list[str] = ["clone", "--from", "production", "--select", "orders", "order_totals"]
_PLANNED_CLONE: dict[str, str] = {"model:orders": "copy", "model:order_totals": "copy"}
_JANITOR_COMMAND: list[str] = ["janitor", "--retention-days", "0"]
# The served location keeps direct-mode state, which the janitor prunes too.
_PLANNED_JANITOR: dict[str, str] = {
    "relation:main.old_orders": "archived",
    "state:main._sqlbuild_consumption": "pruned",
    "state:main._sqlbuild_fingerprints": "pruned",
}
# The stale table under a project that keeps nothing, so a janitor as strict as it may run.
_STALE_ORDERS_KEPT_NO_DAYS: WorkerExecutionTestCase = replace(
    _STALE_ORDERS, files={"sqlbuild_project.toml": _JANITOR_PROJECT + "retention_days = 0\n"}
)
# Two moved models' due old-name views, one of them replaced by hand, instead of the stale table.
_MOVED_VIEWS_KEPT_NO_DAYS: WorkerExecutionTestCase = replace(
    _STALE_ORDERS_KEPT_NO_DAYS,
    warehouse_setup=moved_views(
        "benchmarks/duckshop/edge_cases/orchestration/changed_old_name_view.json"
    ),
)
# A due old-name view left in a schema no model writes any more, which the catalog sync never reads.
_MOVED_OUT_OF_SCHEMA_KEPT_NO_DAYS: WorkerExecutionTestCase = replace(
    _STALE_ORDERS_KEPT_NO_DAYS,
    files={
        "sqlbuild_project.toml": _JANITOR_PROJECT.replace(
            'schema = "main"', 'default_schema = "main"'
        )
        + "retention_days = 0\n"
    },
    warehouse_setup=moved_views(
        "benchmarks/duckshop/edge_cases/orchestration/moved_out_of_schema.json"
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
            description="a clone job's unmanaged upstream source is not in its plan, so not in its run",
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
def test_given_a_clone_or_janitor_job_when_it_runs_then_each_object_is_a_node_with_its_action(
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
            headers={**bearer_headers(worker.api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            nodes: list[dict[str, Any]] = json.load(response)
        log: str = worker.log.read_text()

    assert run["status"] == test_case.worker.expected_status, f"{test_case.description}: {log}"
    listed: dict[str, tuple[str, str | None]] = {
        node["node_key"]: (node["status"], node["action"]) for node in nodes
    }
    assert listed == test_case.expected_nodes, f"{test_case.description}: {log}"
    started: dict[str, bool] = {
        node["node_key"]: node["started_at"] is not None
        and datetime.fromisoformat(node["started_at"]) <= datetime.fromisoformat(node["ended_at"])
        for node in nodes
    }
    assert started == dict.fromkeys(test_case.expected_nodes, True), (
        f"{test_case.description}: each object starts before it finishes"
    )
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
    # A janitor's plan comes from the plan page, so its dry run carries no note pointing elsewhere.
    assert (janitor["selection"], "note" in janitor) == ([], False), (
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
    status, refusal = launched
    assert (status, refusal["error"], refusal["code"]) == (
        400,
        test_case.expected_error,
        "invalid_request",
    ), f"{test_case.description}: {refusal}"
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


@pytest.mark.parametrize(
    "test_case",
    [
        CloneJanitorPlanTestCase(
            description="a clone",
            worker=_CLONE_ORIGIN,
            command=_CLONE_COMMAND,
            expected_plan=_PLANNED_CLONE,
        ),
        CloneJanitorPlanTestCase(
            description="a janitor",
            worker=_STALE_ORDERS_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan=_PLANNED_JANITOR,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clone_or_janitor_command_when_a_person_plans_it_then_the_plan_names_each_node_and_changes_nothing(
    test_case: CloneJanitorPlanTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
        serve_location=True,
    ) as worker:
        planned: dict[str, str] = plan_nodes(worker, signed_in_admin(worker), test_case.command)
        log: str = worker.log.read_text()
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        rows: list[tuple[Any, ...]] = warehouse.execute(test_case.worker.warehouse_query).fetchall()

    assert planned == test_case.expected_plan, f"{test_case.description}: {log}"
    assert rows == [(0,)], f"{test_case.description}: a plan changes nothing"


@pytest.mark.parametrize(
    "test_case",
    [
        CopyPreviewTestCase(
            description="a clone's plan reads the synced copy, so it plans while the warehouse is locked",
            worker=_CLONE_ORIGIN,
            command=_CLONE_COMMAND,
            expected_plan=_PLANNED_CLONE,
            live=False,
            holding=hold_write_lock,
            expected_unknowns=[
                "origin relation existence",
                "origin relation kinds",
                "origin transient tables",
                "sources outside mirrored schemas",
            ],
            expected_connected=False,
        ),
        CopyPreviewTestCase(
            description="a clone's plan checked live reads the warehouse instead of the copy",
            worker=_CLONE_ORIGIN,
            command=_CLONE_COMMAND,
            expected_plan=_PLANNED_CLONE,
            live=True,
            holding=lambda _: nullcontext(),
            expected_unknowns=None,
            expected_connected=True,
        ),
        CopyPreviewTestCase(
            description="a janitor's plan reads the synced copy, so it plans while the warehouse is locked",
            worker=_STALE_ORDERS_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan=_PLANNED_JANITOR,
            live=False,
            holding=hold_write_lock,
            expected_unknowns=[],
            expected_connected=False,
        ),
        CopyPreviewTestCase(
            description="a janitor keeping what is in use leaves each archive candidate unknown, since the copy holds no reads",
            worker=_STALE_ORDERS_KEPT_NO_DAYS,
            command=[*_JANITOR_COMMAND, "--keep-in-use"],
            expected_plan={
                node: action
                for node, action in _PLANNED_JANITOR.items()
                if node != "relation:main.old_orders"
            },
            live=False,
            holding=hold_write_lock,
            expected_unknowns=["whether main.old_orders was read in the last 7d"],
            expected_connected=False,
        ),
        CopyPreviewTestCase(
            description="a janitor's plan from the copy drops a due old-name view and keeps one replaced by hand",
            worker=_MOVED_VIEWS_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan={
                "relation:main.revenue": "dropped",
                "relation:main.refunds": "recorded",
                "state:main._sqlbuild_consumption": "pruned",
                "state:main._sqlbuild_fingerprints": "pruned",
            },
            live=False,
            holding=hold_write_lock,
            expected_unknowns=[],
            expected_connected=False,
        ),
        CopyPreviewTestCase(
            description="a janitor's plan from the copy leaves an old-name view in a schema the sync never reads unknown",
            worker=_MOVED_OUT_OF_SCHEMA_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan={
                "state:main._sqlbuild_consumption": "pruned",
                "state:main._sqlbuild_fingerprints": "pruned",
            },
            live=False,
            holding=hold_write_lock,
            expected_unknowns=["whether old-name view legacy.legacy_orders still exists"],
            expected_connected=False,
        ),
        CopyPreviewTestCase(
            description="a janitor's plan checked live reads the warehouse instead of the copy",
            worker=_STALE_ORDERS_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan=_PLANNED_JANITOR,
            live=True,
            holding=lambda _: nullcontext(),
            expected_unknowns=None,
            expected_connected=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clone_or_janitor_command_when_a_person_plans_it_then_it_plans_from_the_synced_copy_unless_checked_live(
    test_case: CopyPreviewTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
        serve_location=True,
    ) as worker:
        session: tuple[str, str] = signed_in_admin(worker)
        location_log: Path = worker.log.parent / "location.log"
        built: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        for table in ("catalog", "consumption", "fingerprints"):
            wait_for_table_sync(
                worker.api,
                table,
                worker.process,
                location_log,
                after=datetime.fromisoformat(built["ended_at"]),
            )
        logged: int = len(location_log.read_text())
        with test_case.holding(worker.project / "warehouse.duckdb"):
            document: dict[str, Any] = plan_document(
                worker, session, test_case.command, live=test_case.live
            )
        planning_log: str = location_log.read_text()[logged:]

    nodes: dict[str, str] = {node["node"]: node["action"] for node in document.get("nodes", [])}
    assert nodes == test_case.expected_plan, f"{test_case.description}: {document} {planning_log}"
    copy: dict[str, Any] | None = document.get("synced_copy")
    assert (copy or {}).get("unknown_until_run") == test_case.expected_unknowns, (
        f"{test_case.description}: {copy}"
    )
    assert copy is None or copy["synced_at"] is not None, test_case.description
    assert ("Warehouse connected" in planning_log) == test_case.expected_connected, (
        f"{test_case.description}: {planning_log}"
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CloneJanitorPlanTestCase(
            description="a clone",
            worker=_CLONE_ORIGIN,
            command=_CLONE_COMMAND,
            expected_plan=_PLANNED_CLONE,
        ),
        CloneJanitorPlanTestCase(
            description="a janitor",
            worker=_STALE_ORDERS_KEPT_NO_DAYS,
            command=_JANITOR_COMMAND,
            expected_plan=_PLANNED_JANITOR,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_planned_clone_or_janitor_when_its_command_runs_then_its_run_has_exactly_the_planned_nodes(
    test_case: CloneJanitorPlanTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
        serve_location=True,
    ) as worker:
        session: tuple[str, str] = signed_in_admin(worker)
        planned: dict[str, str] = plan_nodes(worker, session, test_case.command)
        run_id: str = str(uuid4())
        _ = person_request(
            worker.api,
            "/api/control/runs/adhoc",
            body={"location_id": worker.api.location_id, "target": "development"}
            | {"run_id": run_id, "command": test_case.command, "reason": "Run the plan"}
            | {"priority": 0},
            session=session,
        )
        _ = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        ran: dict[str, str] = {
            node["node_key"]: node["status"]
            for node in person_read(
                worker.api,
                f"/api/control/locations/{worker.api.location_id}/targets/development/runs/{run_id}/nodes",
                session=session,
            )
        }
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        rows: list[tuple[Any, ...]] = warehouse.execute(test_case.worker.warehouse_query).fetchall()

    assert planned == test_case.expected_plan, test_case.description
    assert ran == dict.fromkeys(planned, "success"), test_case.description
    assert rows == [(1,)], test_case.description
