"""Deliver one model sink through SQLLoad, reading its model on the build's warehouse session."""

from __future__ import annotations

import json
from collections.abc import Callable
from dataclasses import replace
from typing import Any

from sqlbuild._native import run_sqlload_project
from sqlbuild.executor.loads._helpers.tables import loaded_tables
from sqlbuild.executor.loads.classes.committed_rows import CommittedRows
from sqlbuild.executor.loads.constants import LOAD_CANCELLED, NO_WINDOW, SINK_CANCELLED
from sqlbuild.executor.loads.main._cancellable_load import cancellable_load
from sqlbuild.executor.loads.models import LoadedTable
from sqlbuild.executor.loads.types import SqlloadWindow


def run_sink(
    *,
    node: str,
    project: str,
    sessions: dict[str, dict[str, object]],
    reload: bool,
    on_rows: Callable[[int], None] | None,
    rebuild_allowed: bool = False,
    window: SqlloadWindow = NO_WINDOW,
) -> tuple[LoadedTable, ...]:
    """The table a sink's `project` delivers in `window`, reloading it when `reload`."""
    committed: CommittedRows = CommittedRows(on_rows=on_rows)
    with cancellable_load(node=node) as cancel:
        report: dict[str, Any] = json.loads(
            run_sqlload_project(
                project=project,
                sessions=sessions,
                plan=([], [], ((reload, rebuild_allowed), window)),
                hooks=(committed, None, cancel),
            )
        )
    reason: str = SINK_CANCELLED.format(rows=committed.total)
    return tuple(
        replace(table, error=reason) if (table.error or "").endswith(LOAD_CANCELLED) else table
        for table in loaded_tables(report=report)
    )
