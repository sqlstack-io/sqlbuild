"""A serving location copies a finished server run's Recall into the target's own store once."""

import json
import subprocess
import sys
import time
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RecallDeliveryTestCase,
    ScheduledWorker,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_health_reports,
    scheduled_worker,
    wait_for_run,
)

RECALL_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[connections.history]\nadapter = "sqlite"\npath = "recall.sqlite3"\n'
    '[targets.development]\nconnection = "local"\nschema = "main"\n'
    '[recall]\nwrite_connection = "history"\nread_connection = "history"\n'
)


def delivery_reports(worker: ScheduledWorker) -> list[dict[str, Any]]:
    """The location's Recall delivery reports, oldest first."""
    return [
        report["report"]["health"]
        for report in reversed(location_health_reports(worker.api))
        if report["report"]["health"]["kind"] == "recall_delivery"
    ]


def wait_for_report(worker: ScheduledWorker, after: int, wanted: Any) -> list[dict[str, Any]]:
    """Reports once one past the first `after` satisfies `wanted`."""
    deadline: float = time.monotonic() + 60
    while True:
        reports: list[dict[str, Any]] = delivery_reports(worker)
        if any(wanted(report) for report in reports[after:]):
            return reports
        assert worker.process.poll() is None, worker.log.read_text()
        assert time.monotonic() < deadline, (reports, worker.log.read_text())
        time.sleep(0.5)


def recall_query(project: Path, sql: str) -> list[dict[str, Any]]:
    """Rows from the target's own store, through `sqb recall query`."""
    result: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "recall",
            "query",
            "--json",
            "--target",
            "development",
            sql,
        ],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    document: dict[str, Any] = json.loads(result.stdout)
    return [dict(zip(document["columns"], row, strict=True)) for row in document["rows"]]


def listed_invocations(worker: ScheduledWorker) -> set[str]:
    """The worker invocations the server lists for delivery."""
    request: Request = Request(
        f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development"
        "/recall-deliveries?since=2000-01-01T00:00:00Z",
        headers={"Authorization": f"Bearer {worker.api.bearer}"},
    )
    with urlopen(request, timeout=5) as response:
        return {row["invocation_id"] for row in json.load(response)}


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
        ),
        RecallDeliveryTestCase(
            "a store that cannot be written until the first pass reports it",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"sqlbuild_project.toml": RECALL_PROJECT},
            blocked_first=True,
        ),
    ],
    ids=lambda test_case: test_case.description,
)
def test_server_run_recall_reaches_the_target_store_once(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, test_case: RecallDeliveryTestCase
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    with scheduled_worker(tmp_path, monkeypatch, test_case, serve_location=True) as worker:
        store: Path = worker.project / "recall.sqlite3"
        if test_case.blocked_first:
            store.chmod(0o444)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == "success", worker.log.read_text()
        listed: set[str] = listed_invocations(worker)
        assert listed, "the server lists the run's worker invocations"
        if test_case.blocked_first:
            blocked: list[dict[str, Any]] = wait_for_report(
                worker, 0, lambda report: report["missing"] == len(listed) and report["error"]
            )
            assert blocked[-1]["delivered"] == 0
            store.chmod(0o644)
        reports: list[dict[str, Any]] = wait_for_report(
            worker, 0, lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in reports) == len(listed), reports
        copies: str = (
            "SELECT invocation_id, count(*) AS copies FROM invocations WHERE invocation_id IN "
            f"({', '.join(repr(invocation) for invocation in sorted(listed))}) "
            "GROUP BY invocation_id"
        )
        assert {
            row["invocation_id"]: row["copies"] for row in recall_query(worker.project, copies)
        } == {invocation: 1 for invocation in listed}
        events: list[dict[str, Any]] = recall_query(
            worker.project,
            "SELECT count(*) AS events FROM events WHERE invocation_id IN "
            f"({', '.join(repr(invocation) for invocation in sorted(listed))})",
        )
        assert events[0]["events"] > 0
        # A later pass finds nothing missing and copies nothing again.
        settled: list[dict[str, Any]] = wait_for_report(
            worker, len(reports), lambda report: report["missing"] == 0
        )
        assert settled[-1]["delivered"] == 0, settled
        assert {
            row["invocation_id"]: row["copies"] for row in recall_query(worker.project, copies)
        } == {invocation: 1 for invocation in listed}
