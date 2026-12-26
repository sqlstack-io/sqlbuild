"""Adapter test helpers: stopping a running run, and a warehouse that can't start."""

from __future__ import annotations

import os
import threading
import time
import uuid
from collections.abc import Callable
from typing import Any, NoReturn

import pytest
from dagnet.runtime.observability.main.run_scope import run_scope

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import RunStatementsCancellation

_FIND_SECONDS: float = 60.0
_UNAVAILABLE_OUTCOME: dict[bool, Callable[[str], NoReturn]] = {
    True: pytest.fail,
    False: pytest.skip,
}


def warehouse_unavailable(reason: str) -> NoReturn:
    """Skip a test whose warehouse can't start locally; fail it in CI, where the warehouse must."""

    _UNAVAILABLE_OUTCOME[os.environ.get("GITHUB_ACTIONS") == "true"](reason)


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
