"""Run one load through SQLLoad on the build's warehouse sessions."""

from __future__ import annotations

import json
from collections.abc import Callable, Mapping
from typing import Any

from sqlbuild._native import LoadPlanEntry, SourceEntry, run_sqlload_project
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.loads._helpers.tables import (
    missing_message,
    required_tables,
    selected_tables,
)
from sqlbuild.executor.loads.exceptions import LoadRunError
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.executor.loads.models import LoadedTable, LoadProject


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
    on_table: Callable[[str, int | None, str | None, list[str]], None] | None = None,
) -> tuple[LoadedTable, ...]:
    """Each table `entry` loads, `on_rows` hearing the committed total after each commit and
    `on_table` each table's name, rows, error and the required source tables it is, as it
    finishes."""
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
                entry.is_reload,
            ),
            callbacks=(on_rows, on_table),
        )
    )
    if report["missing"]:
        raise LoadRunError(
            missing_message(load=entry.name, missing=report["missing"], planned=report["planned"])
        )
    return tuple(
        LoadedTable(
            table=table["table"],
            rows=table["rows"],
            error=table["error"],
            changes=tuple(table["changes"]),
            retryable=table["retryable"],
            warnings=tuple(table["warnings"]),
        )
        for table in report["tables"]
    )
