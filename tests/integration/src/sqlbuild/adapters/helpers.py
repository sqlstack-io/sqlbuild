"""Run a long statement as part of a run, and stop it from another connection."""

from __future__ import annotations

import threading
import time
import uuid
from collections.abc import Callable
from typing import Any

from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.main.current_warehouse_user import current_warehouse_user
from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.runtime.observability.main.run_scope import run_scope

_FIND_SECONDS: float = 60.0


def cancel_running_run(
    *, adapter: StrictAdapter, connect: Callable[[], Any], worker_connection: Any, sql: str
) -> tuple[RunStatementsCancellation, BaseException | None, float]:
    """Start `sql` in a new run on its own connection, then cancel it from `worker_connection`.

    The run's connection opens inside the run, as a build's does, and with the worker's
    credentials. Returns the first cancellation that stopped something, the error the run's
    statement ended with, and the seconds from the check starting to the statement ending.
    """

    run_id: str = f"cancel-{uuid.uuid4().hex[:12]}"
    principal: str | None = current_warehouse_user(adapter=adapter, connection=worker_connection)
    outcome: list[BaseException | None] = []

    def run() -> None:
        with run_scope(run_id):
            run_connection: Any = connect()
            try:
                _ = adapter.execute(connection=run_connection, sql=sql)
                outcome.append(None)
            except BaseException as error:
                outcome.append(error)
            finally:
                try:
                    adapter.close(run_connection)
                except Exception:
                    pass

    thread: threading.Thread = threading.Thread(target=run, daemon=True)
    thread.start()
    started: float = time.monotonic()
    result: RunStatementsCancellation = RunStatementsCancellation(confirmed=True)
    while time.monotonic() - started < _FIND_SECONDS and thread.is_alive():
        result = adapter.cancel_run_statements(
            connection=worker_connection, run_id=run_id, principal=principal
        )
        if result.cancelled or not result.confirmed:
            break
        time.sleep(1)
    thread.join(timeout=_FIND_SECONDS)
    return result, outcome[0] if outcome else None, time.monotonic() - started
