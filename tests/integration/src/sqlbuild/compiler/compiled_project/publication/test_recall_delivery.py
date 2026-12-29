"""A serving location copies a finished server run's Recall into the target's own store once."""

import sqlite3
from contextlib import closing
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RecallDeliveryTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    ending_at_risk_project,
    hold_writer_as_run_ends,
    orphaned_delivery,
    recall_delivery_invocations,
    recall_delivery_reports,
    recall_headers,
    recall_table_rows,
    recall_view_rows,
    request_job_run,
    restore_recall_header,
    scheduled_worker,
    stop_before_invocations_rows,
    store_conflicting_endings,
    store_late_endings,
    target_recall_copies,
    target_recall_events,
    wait_for_recall_delivery,
    wait_for_run,
)

# The store sits beside the project, not in it: a location republishes when a store inside its
# project directory changes.
RECALL_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[connections.history]\nadapter = "sqlite"\npath = "../recall.sqlite3"\n'
    '[targets.development]\nconnection = "local"\nschema = "main"\n'
    '[recall]\nwrite_connection = "history"\nread_connection = "history"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a writable store",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            expected_copies=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_finished_server_run_when_its_location_delivers_then_the_target_store_holds_it_once(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        assert listed, "the server lists the run's worker invocations"
        reports: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in reports) == len(listed), reports
        expected: dict[str, int] = dict.fromkeys(listed, test_case.expected_copies)
        assert target_recall_copies(worker.project, listed) == expected
        assert target_recall_events(worker.project, listed) > 0
        # A scheduled run is recorded as the command it ran, marked as orchestrated.
        assert recall_view_rows(
            worker.project.parent / "recall.sqlite3",
            "SELECT invocation_id, command, subcommand, origin FROM invocations "
            "WHERE invocation_id IN (?)",
            listed,
        ) == sorted((invocation, "build", None, "orchestrated") for invocation in listed)
        # A later pass finds nothing missing and copies nothing again.
        settled: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(reports), lambda report: report["missing"] == 0
        )
        assert settled[-1]["delivered"] == 0, settled
        assert target_recall_copies(worker.project, listed) == expected


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a read-only store",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            expected_copies=1,
        ),
        RecallDeliveryTestCase(
            "a store the location cannot read",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            expected_copies=1,
            blocked_mode=0o000,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unwritable_target_store_when_a_server_run_finishes_then_its_backlog_shows_until_it_drains(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store: Path = worker.project.parent / "recall.sqlite3"
        store.chmod(test_case.blocked_mode)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        blocked: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == len(listed) and bool(report.get("error"))
        )
        assert blocked[-1]["delivered"] == 0, blocked
        # Every failing pass still says which runs wait, so the server knows what pruning would lose.
        assert blocked[-1]["oldest_missing_at"] is not None, blocked
        store.chmod(0o644)
        drained: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(blocked), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in drained) == len(listed), drained
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(
            listed, test_case.expected_copies
        )


GROUP_FILES: dict[str, str] = {
    "sqlbuild_project.toml": RECALL_PROJECT,
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table, columns (\n"
        "  amount (type INTEGER, audits [accepted_values (values [17])])));\n"
        "SELECT 17 AS amount\n"
    ),
    "sql/models/totals.sql": (
        "MODEL (description 'Totals.', materialized table);\n"
        'SELECT sum(amount) AS amount FROM __ref("orders")\n'
    ),
    "orchestration/jobs/orders_job.toml": (
        'name = "orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
    ),
    "orchestration/jobs/totals_job.toml": (
        'name = "totals_job"\ndescription = "Build totals."\nselect = "totals"\n'
    ),
    "orchestration/job_groups/nightly_job_group.toml": (
        'name = "nightly_job_group"\n'
        'description = "Orders, then totals."\n'
        'jobs = ["orders_job", "totals_job"]\n'
    ),
}
STATEMENTS: str = (
    "SELECT invocation_id, statement_id, resource_name, statement_kind, outcome, sql_digest "
    "FROM statements WHERE invocation_id IN (?)"
)
# The job, run, group run and retry each delivered invocation with a context names; a first try has no retry.
SERVER_RUNS: str = (
    "SELECT integration_job, integration_run_id, integration_group_run_id, integration_retry "
    "FROM invocations WHERE invocation_id IN (?) AND integration_run_id IS NOT NULL"
)
AUDIT_RESULTS: str = (
    "SELECT invocation_id, event_id, audit_name, outcome, violation_count "
    "FROM audit_results WHERE invocation_id IN (?)"
)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a group of two jobs, one with an audit",
            "SELECT 17 AS amount",
            "SELECT amount FROM totals",
            "success",
            [(17,)],
            files=GROUP_FILES,
            default_job_files={},
            queued=("nightly_job_group",),
            expected_members=("orders_job", "totals_job"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_finished_group_run_when_its_location_delivers_then_the_store_reads_each_member_as_the_server_does(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        runs: list[dict[str, Any]] = [
            wait_for_run(worker.api, worker.process, worker.log, job_key=member)
            for member in test_case.expected_members
        ]
        assert {run["status"] for run in runs} == {test_case.expected_status}, (
            worker.log.read_text()
        )
        listed: set[str] = recall_delivery_invocations(worker)
        # A pass that started once every member finished.
        _ = wait_for_recall_delivery(
            worker, len(recall_delivery_reports(worker)) + 1, lambda report: report["missing"] == 0
        )
        store: Path = worker.project.parent / "recall.sqlite3"
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(listed, 1)
        statements: list[tuple[Any, ...]] = recall_view_rows(store, STATEMENTS, listed)
        assert {row[2] for row in statements} >= {"orders", "totals"}, statements
        assert statements == recall_view_rows(worker.control_store, STATEMENTS, listed)
        audits: list[tuple[Any, ...]] = recall_view_rows(store, AUDIT_RESULTS, listed)
        assert audits == recall_view_rows(worker.control_store, AUDIT_RESULTS, listed)
        assert [(row[2], row[3]) for row in audits] == [("accepted_values", "pass")], audits
        assert recall_table_rows(store, listed) == recall_table_rows(worker.control_store, listed)
        assert set(recall_view_rows(store, SERVER_RUNS, listed)) == {
            (run["job_key"], run["run_id"], run["parent_run_id"], None) for run in runs
        }


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a pass stopped after writing every table but the invocations row",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            warehouse_setup=stop_before_invocations_rows,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_copy_stopped_before_its_invocations_row_when_a_later_pass_completes_it_then_no_table_holds_a_row_twice(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        store: Path = worker.project.parent / "recall.sqlite3"
        stopped: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: "stopped before" in str(report.get("error"))
        )
        partial: dict[str, int] = recall_table_rows(store, listed)
        assert partial["recall_invocations"] == 0, partial
        assert partial["recall_events"] > 0, partial
        with closing(sqlite3.connect(store)) as writer, writer:
            _ = writer.execute("DROP TRIGGER stop_before_invocations")
        _ = wait_for_recall_delivery(
            worker, len(stopped), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(listed, 1)
        assert recall_table_rows(store, listed) == recall_table_rows(worker.control_store, listed)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a worker invocation whose header never reached the server",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            heartbeat_seconds="0.5",
            expected_incomplete=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_invocation_without_its_header_when_its_heartbeats_go_stale_then_the_store_holds_it_marked_incomplete(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    monkeypatch.setenv("SQLBUILD_RECALL_HEARTBEAT_SECONDS", test_case.heartbeat_seconds)
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store, listed, orphan, header, blocked = orphaned_delivery(worker, test_case.blocked_mode)
        assert blocked[-1]["delivered"] == 0, blocked
        drained: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(blocked), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        # The stand-in names the command and subcommand the first heartbeat recorded.
        expected: dict[str, tuple[Any, ...]] = recall_headers(worker.control_store, listed) | {
            orphan: (header["command"], header["subcommand"], 1)
        }
        assert recall_headers(store, listed) == expected
        assert sum(report.get("incomplete", 0) for report in drained) == (
            test_case.expected_incomplete
        ), drained
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(listed, 1)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a worker killed after its header, before its delivery rows",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            heartbeat_seconds="0.5",
            removed=("recall_delivery",),
        ),
        RecallDeliveryTestCase(
            "a worker killed before its header and its delivery rows",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            heartbeat_seconds="0.5",
            expected_incomplete=1,
            removed=("recall_invocations", "recall_delivery"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_killed_before_its_delivery_rows_when_its_run_settles_then_the_store_holds_it_once_marked_incomplete(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    monkeypatch.setenv("SQLBUILD_RECALL_HEARTBEAT_SECONDS", test_case.heartbeat_seconds)
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store, listed, orphan, _, blocked = orphaned_delivery(
            worker, test_case.blocked_mode, test_case.removed
        )
        drained: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(blocked), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in drained[len(blocked) :]) == len(listed)
        assert sum(report.get("incomplete", 0) for report in drained) == (
            test_case.expected_incomplete
        ), drained
        # Each stream gets a delivery row with nothing counted and its flush incomplete.
        stand_ins: list[tuple[Any, ...]] = recall_view_rows(
            store,
            "SELECT stream, accepted, flush_complete FROM recall_delivery WHERE invocation_id IN (?)",
            {orphan},
        )
        assert stand_ins == sorted(
            (stream, 0, 0)
            for stream in ("artifacts", "diagnostics", "events", "invocation", "output")
        )
        shown: list[tuple[Any, ...]] = recall_view_rows(
            store,
            "SELECT flush_complete, complete FROM output_invocations WHERE invocation_id IN (?)",
            {orphan},
        )
        assert shown == [(0, 0)]
        # The delivery rows mark it delivered, so later passes copy nothing again.
        settled: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(drained), lambda report: report["missing"] == 0
        )
        assert settled[-1]["delivered"] == 0, settled
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(listed, 1)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "a worker invocation whose header reaches the server late",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            heartbeat_seconds="30",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_invocation_waiting_for_its_header_when_the_header_arrives_then_the_store_holds_its_own(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    monkeypatch.setenv("SQLBUILD_RECALL_HEARTBEAT_SECONDS", test_case.heartbeat_seconds)
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store, listed, orphan, header, blocked = orphaned_delivery(worker, test_case.blocked_mode)
        # Its last heartbeat stays fresh for 90 seconds, so it waits while the rest of the run copies.
        waiting: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(blocked), lambda report: report["missing"] == 1 and not report.get("error")
        )
        assert sum(report["delivered"] for report in waiting[len(blocked) :]) == len(listed) - 1
        # A later run of the job still delivers in full while the orphan waits.
        later: dict[str, Any] = request_job_run(worker, "annual_orders_job")
        assert later["status"] == "success", worker.log.read_text()
        unrelated: set[str] = recall_delivery_invocations(worker) - listed
        assert unrelated, worker.log.read_text()
        later_passes: int = len(waiting)
        waiting = wait_for_recall_delivery(
            worker, later_passes, lambda report: report["missing"] == 1 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in waiting[later_passes:]) == len(unrelated)
        assert target_recall_copies(worker.project, unrelated) == dict.fromkeys(unrelated, 1)
        assert orphan not in recall_headers(store, listed)
        restore_recall_header(worker.control_store, header)
        settled: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(waiting), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert recall_headers(store, listed) == recall_headers(worker.control_store, listed)
        assert sum(report.get("incomplete", 0) for report in settled) == (
            test_case.expected_incomplete
        ), settled
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(listed, 1)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallDeliveryTestCase(
            "the control store's writer held from just before the run ends",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            heartbeat_seconds="0.5",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_whose_ending_is_dropped_when_its_run_completes_then_the_store_reads_it_completed_with_incomplete_history(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    monkeypatch.setenv("SQLBUILD_RECALL_HEARTBEAT_SECONDS", test_case.heartbeat_seconds)
    marker: Path = tmp_path / "ending.csv"
    files, job = ending_at_risk_project(RECALL_PROJECT, marker)
    case: RecallDeliveryTestCase = replace(test_case, files=files, default_job_files=job)
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        hold_writer_as_run_ends(worker, marker)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        copied: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        store: Path = worker.project.parent / "recall.sqlite3"
        endings: str = (
            "SELECT i.status, d.flush_complete, (SELECT group_concat(e.producer) FROM recall_events e "
            "WHERE e.invocation_id = i.invocation_id "
            "AND e.event_type IN ('invocation_completed', 'invocation_failed')) "
            "FROM invocations i JOIN recall_delivery d "
            "ON d.invocation_id = i.invocation_id AND d.stream = 'invocation' "
            "WHERE i.invocation_id IN (?)"
        )
        assert recall_view_rows(store, endings, listed) == [("completed", 0, "scheduler")] * len(
            listed
        )
        # The worker's own ending reaching the server after the copy changes nothing.
        store_late_endings(worker.control_store, listed)
        _ = wait_for_recall_delivery(worker, len(copied), lambda report: report["missing"] == 0)
        assert recall_view_rows(store, endings, listed) == [("completed", 0, "scheduler")] * len(
            listed
        )
        # A worker ending the store holds beside the reported one never outranks it.
        store_conflicting_endings(store, listed)
        shown: str = "SELECT status FROM invocations WHERE invocation_id IN (?)"
        assert recall_view_rows(store, shown, listed) == [("completed",)] * len(listed)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
