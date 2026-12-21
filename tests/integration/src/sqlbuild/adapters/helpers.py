"""Run a long statement as part of a run, and stop it from another connection."""

from __future__ import annotations

import threading
import time
import uuid
from collections.abc import Callable
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.runtime.observability.main.run_scope import run_scope

_FIND_SECONDS: float = 60.0


def cancel_running_run(
    *, adapter: BaseAdapter, connect: Callable[[], Any], worker_connection: Any, sql: str
) -> tuple[RunStatementsCancellation, BaseException | None, float]:
    """Run `sql` in a new run, cancel it from `worker_connection`; result, error and seconds."""

    # The run's connection opens inside the run, as a build's does, with the worker's credentials.

    run_id: str = f"cancel-{uuid.uuid4().hex[:12]}"
    principal: str = str(
        adapter.query(
            connection=worker_connection,
            sql=f"SELECT {adapter.render_current_warehouse_user()}",
            limit=1,
        ).rows[0][0]
    )
    outcome: list[BaseException | None] = [None]

    def run() -> None:
        with run_scope(run_id):
            run_connection: Any = connect()
            try:
                _ = adapter.execute(connection=run_connection, sql=sql)
            except BaseException as error:
                outcome[0] = error
            finally:
                try:
                    adapter.close(run_connection)
                except Exception:
                    pass

    thread: threading.Thread = threading.Thread(target=run, daemon=True)
    thread.start()
    started: float = time.monotonic()
    result: RunStatementsCancellation = RunStatementsCancellation(confirmed=True)
    # Warehouses list a new statement after a delay, so look again until the check stops one.
    while (
        result.confirmed
        and not result.cancelled
        and thread.is_alive()
        and time.monotonic() - started < _FIND_SECONDS
    ):
        time.sleep(1)
        result = adapter.cancel_run_statements(
            connection=worker_connection,
            run_id=run_id,
            principal=principal,
            untagged_statements=0,
        )
    thread.join(timeout=_FIND_SECONDS)
    return result, outcome[0], time.monotonic() - started
