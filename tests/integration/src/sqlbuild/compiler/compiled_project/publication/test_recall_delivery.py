"""A serving location copies a finished server run's Recall into the target's own store once."""

from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RecallDeliveryTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    recall_delivery_invocations,
    scheduled_worker,
    target_recall_copies,
    target_recall_events,
    wait_for_recall_delivery,
    wait_for_run,
)

RECALL_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[connections.history]\nadapter = "sqlite"\npath = "recall.sqlite3"\n'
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
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_unwritable_target_store_when_a_server_run_finishes_then_its_backlog_shows_until_it_drains(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store: Path = worker.project / "recall.sqlite3"
        store.chmod(0o444)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        blocked: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == len(listed) and bool(report["error"])
        )
        assert blocked[-1]["delivered"] == 0, blocked
        store.chmod(0o644)
        drained: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(blocked), lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in drained) == len(listed), drained
        assert target_recall_copies(worker.project, listed) == dict.fromkeys(
            listed, test_case.expected_copies
        )
