"""Run one load through SQLLoad on the build's warehouse sessions."""

from __future__ import annotations

import json
from collections.abc import Callable, Mapping
from typing import Any

from sqlbuild._native import LoadPlanEntry, SourceEntry, run_sqlload_project
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.loads._helpers.tables import (
    loaded_tables,
    missing_message,
    required_tables,
    selected_tables,
)
from sqlbuild.executor.loads.constants import NO_WINDOW
from sqlbuild.executor.loads.exceptions import LoadRunError
from sqlbuild.executor.loads.main._cancellable_load import cancellable_load
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.executor.loads.models import LoadedTable, LoadProject
from sqlbuild.executor.loads.types import SqlloadWindow, TableHeard


def run_load(
    *,
    entry: LoadPlanEntry,
    project: LoadProject,
    source_map: Mapping[str, SourceEntry],
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    base_connection: Any,
    database: str | None,
    on_rows: Callable[[int], None] | None = None,
    on_table: TableHeard | None = None,
    run: tuple[bool, SqlloadWindow] = (False, NO_WINDOW),
) -> tuple[LoadedTable, ...]:
    """Each table `entry` loads in `run`'s window, rebuilding a table only when `run` allows it."""
    with cancellable_load(node=f"load:{entry.name}") as cancel:
        report: dict[str, Any] = json.loads(
            run_sqlload_project(
                project=project.text,
                sessions=load_sessions(
                    session=project.session,
                    adapter=adapter,
                    connection_config=connection_config,
                    base_connection=base_connection,
                    database=database,
                    loads=SOURCE_LOADS,
                ),
                plan=(
                    selected_tables(entry=entry, source_map=source_map),
                    required_tables(entry=entry, source_map=source_map),
                    ((entry.is_reload, run[0]), run[1]),
                ),
                hooks=(on_rows, on_table, cancel),
            )
        )
    if report["missing"]:
        raise LoadRunError(
            missing_message(load=entry.name, missing=report["missing"], planned=report["planned"])
        )
    return loaded_tables(report=report)
