from __future__ import annotations

import json
import threading
from typing import Any

from sqlbuild._native import run_sqlload_project
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.main.open_load_session import open_load_session


def load_errors(*, project: str, adapter: BaseAdapter, base_connection: Any) -> list[str | None]:
    """Load `project` into the DuckDB database of `base_connection`: each table's error."""

    def opener() -> LoadSession:
        return open_load_session(
            adapter=adapter, connection_config={}, base_connection=base_connection
        )

    report: dict[str, Any] = json.loads(
        run_sqlload_project(
            project=project,
            sessions={
                "warehouse": {
                    "adapter": "duckdb",
                    "database": None,
                    "opener": opener,
                    "description": "a DuckDB file",
                }
            },
            plan=([], [], False),
        )
    )
    return [table["error"] for table in report["tables"]]


def committed_totals(
    *, project: str, adapter: BaseAdapter, base_connection: Any
) -> tuple[list[int], set[int]]:
    """Load `project`: each committed total `on_rows` heard, in order, and the threads it heard
    them on."""

    totals: list[int] = []
    threads: set[int] = set()

    def on_rows(total: int) -> None:
        totals.append(total)
        threads.add(threading.get_ident())

    def opener() -> LoadSession:
        return open_load_session(
            adapter=adapter, connection_config={}, base_connection=base_connection
        )

    _ = run_sqlload_project(
        project=project,
        sessions={
            "warehouse": {
                "adapter": "duckdb",
                "database": None,
                "opener": opener,
                "description": "a DuckDB file",
            }
        },
        plan=([], [], False),
        on_rows=on_rows,
    )
    return totals, threads
