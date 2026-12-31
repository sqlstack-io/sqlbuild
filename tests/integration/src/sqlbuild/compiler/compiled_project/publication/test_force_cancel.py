"""A person forces the cancel of a run whose worker ignores it: the worker is killed at once, and
the run's write claims are released only after it exits. A force needs a cancel in progress."""

import os
import time
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ForceCancelTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.cancel.helpers import (
    alive,
    cancel_response,
    claims,
    ended,
    stubborn_run,
    worker_stop,
)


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
                    "the cancel was forced, so the run process was killed without waiting for it to stop",
                )
            ],
            expected_stop={"grace_seconds": 60, "killed_after_terminate": True},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_ignoring_its_cancel_when_a_person_forces_it_then_it_stops_before_claims_release(
    test_case: ForceCancelTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with stubborn_run(tmp_path, monkeypatch) as run:
        assert cancel_response(run, {}) == (200, {"applied": True})
        time.sleep(3)
        assert (alive(run.pid), claims(run)) == (True, [(1,)]), run.worker.log.read_text()

        assert cancel_response(run, {"force": True}) == test_case.expected_force_response
        stopped: list[tuple[Any, ...]] = ended(run)

        assert (alive(run.pid), stopped) == (False, test_case.expected_end), (
            run.worker.log.read_text()
        )
        assert claims(run) == [(0,)]
        assert worker_stop(run) == {"run_id": run.run_id} | test_case.expected_stop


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
        response: tuple[int, Any] = cancel_response(run, {"force": True})
        time.sleep(3)

        assert response == test_case.expected_force_response
        assert (alive(run.pid), claims(run)) == (True, test_case.expected_end)
