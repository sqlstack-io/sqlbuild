"""A run whose worker ignores its cancel, and how a person cancels and forces it."""

import json
import os
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any, NamedTuple
from urllib.error import HTTPError
from uuid import uuid4

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    ScheduledWorker,
    control_query,
    scheduled_worker,
    uncooperative_worker_pid,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_read,
    person_request,
    provision_person,
)

FORCE_REASON: str = "the worker ignores the cancel"
# Long enough for an ignored SIGTERM to show, far short of the 60 seconds before an unforced kill.
FORCED_STOP_SECONDS: float = 20


class StubbornRun(NamedTuple):
    """A run whose worker ignores SIGTERM, and an admin's session on its server."""

    worker: ScheduledWorker
    pid: int
    run_id: str
    session: tuple[str, str]
    database: str


@contextmanager
def stubborn_run(directory: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[StubbornRun]:
    """A scheduled run on the uncooperative launcher, once its worker has started."""
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        "a worker that ignores SIGTERM", "SELECT 23 AS amount", "", "", [], launcher="uncooperative"
    )
    with scheduled_worker(
        directory,
        monkeypatch,
        execution,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        pid: int = uncooperative_worker_pid(worker)
        database: str = f"sqlite://{worker.control_store}"
        admin: dict[str, Any] = provision_person(
            directory / "control", "create-user", "orders-admin"
        )
        yield StubbornRun(
            worker,
            pid,
            str(control_query(database, "SELECT run_id FROM sqb_runs")[0][0]),
            person_login(worker.api, admin["name"]),
            database,
        )


def cancel_response(run: StubbornRun, extra: dict[str, Any]) -> tuple[int, Any]:
    """A person's cancel of the run with `extra` request fields, such as `force`, as (HTTP status,
    response body or the server's error)."""
    body: dict[str, Any] = {"run_id": run.run_id, "event_id": str(uuid4()), "reason": FORCE_REASON}
    try:
        return 200, person_request(
            run.worker.api,
            "/api/control/runs/cancel",
            body=body | extra,
            session=run.session,
        )
    except HTTPError as error:
        return error.code, json.loads(error.read())["error"]


def alive(pid: int) -> bool:
    """Whether process `pid` still exists."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def ended(run: StubbornRun) -> list[tuple[Any, ...]]:
    """The run's status and reason once it ends and its worker is gone, waiting at most
    `FORCED_STOP_SECONDS`; empty when it doesn't."""
    deadline: float = time.monotonic() + FORCED_STOP_SECONDS
    rows: list[tuple[Any, ...]] = []
    while time.monotonic() < deadline and not (rows and not alive(run.pid)):
        rows = control_query(
            run.database,
            "SELECT status, status_reason FROM sqb_runs WHERE run_id=? "
            "AND status IN ('success', 'failed', 'cancelled')",
            run.run_id,
        )
        time.sleep(0.1)
    return rows


def claims(run: StubbornRun) -> list[tuple[Any, ...]]:
    """How many write claims the server holds."""
    return control_query(run.database, "SELECT count(*) FROM sqb_write_claims")


def worker_stop(run: StubbornRun) -> dict[str, Any]:
    """The grace the person run listing says the server gave the run's worker after SIGTERM, and
    whether it sent SIGKILL after it; the stubborn run is the listing's only run."""
    listed: list[dict[str, Any]] = person_read(
        run.worker.api,
        f"/api/control/locations/{run.worker.api.location_id}/targets/development/runs",
        session=run.session,
    )["runs"]
    stop: dict[str, Any] = listed[0]["worker_stop"]
    return {
        "run_id": listed[0]["run_id"],
        "grace_seconds": stop["grace_seconds"],
        "killed_after_terminate": stop["sigterm_at"] <= stop["sigkill_at"],
    }
