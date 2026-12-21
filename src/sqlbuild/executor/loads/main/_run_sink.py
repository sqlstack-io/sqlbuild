"""Deliver one model sink through SQLLoad, reading its model on the build's warehouse session."""

from __future__ import annotations

import json
from collections.abc import Callable
from typing import Any

from sqlbuild._native import run_sqlload_project
from sqlbuild.executor.loads._helpers.tables import loaded_tables
from sqlbuild.executor.loads.models import LoadedTable


def run_sink(
    *,
    project: str,
    sessions: dict[str, dict[str, object]],
    reload: bool,
    on_rows: Callable[[int], None] | None,
) -> tuple[LoadedTable, ...]:
    """The table a sink's `project` delivers, reloading it when `reload`."""
    report: dict[str, Any] = json.loads(
        run_sqlload_project(
            project=project, sessions=sessions, plan=([], [], reload), callbacks=(on_rows, None)
        )
    )
    return loaded_tables(report=report)
