"""A person forces the cancel of a run whose worker ignores it: the worker is killed at once, and
the run's write claims are released only after it exits. A force needs a cancel in progress."""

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
    ForceCancelTestCase,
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


def cancel_response(run: StubbornRun, *, force: bool) -> tuple[int, Any]:
    """A person's cancel of the run, forced or not, as (HTTP status, response body or error)."""
    body: dict[str, Any] = {"run_id": run.run_id, "event_id": str(uuid4()), "reason": FORCE_REASON}
    try:
        return 200, person_request(
            run.worker.api,
            "/api/control/runs/cancel",
            body=body | ({"force": True} if force else {}),
            session=run.session,
        )
    except HTTPError as error:
        text: bytes = error.read()
        return error.code, json.loads(text)["error"] if text.startswith(b"{") else text.decode()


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


@pytest.mark.skipif(os.name != "posix", reason="POSIX TERM/KILL escalation")
@pytest.mark.parametrize(
    "test_case",
    [
        ForceCancelTestCase(
            "a forced cancel kills a worker that ignores the cancel, then releases its claims",
            expected_force_response=(200, {"applied": True}),
            expected_end=[
                (
                    "cancelled",
                    "the cancel was forced, so the worker was killed without waiting for it to stop",
                )
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_ignoring_its_cancel_when_a_person_forces_it_then_it_stops_before_claims_release(
    test_case: ForceCancelTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with stubborn_run(tmp_path, monkeypatch) as run:
        assert cancel_response(run, force=False) == (200, {"applied": True})
        time.sleep(3)
        assert (alive(run.pid), claims(run)) == (True, [(1,)]), run.worker.log.read_text()

        assert cancel_response(run, force=True) == test_case.expected_force_response
        stopped: list[tuple[Any, ...]] = ended(run)

        assert (alive(run.pid), stopped) == (False, test_case.expected_end), (
            run.worker.log.read_text()
        )
        assert claims(run) == [(0,)]


@pytest.mark.skipif(os.name != "posix", reason="POSIX TERM/KILL escalation")
@pytest.mark.parametrize(
    "test_case",
    [
        ForceCancelTestCase(
            "a forced cancel without a cancel in progress is refused and the worker keeps running",
            expected_force_response=(
                400,
                "only a run being cancelled can be forced; cancel it first",
            ),
            expected_end=[(1,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_running_run_when_a_person_forces_a_cancel_first_then_it_is_refused(
    test_case: ForceCancelTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with stubborn_run(tmp_path, monkeypatch) as run:
        response: tuple[int, Any] = cancel_response(run, force=True)
        time.sleep(3)

        assert response == test_case.expected_force_response
        assert (alive(run.pid), claims(run)) == (True, test_case.expected_end)
