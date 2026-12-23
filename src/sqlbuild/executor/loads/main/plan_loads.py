"""The plan with SQLLoad's plan of each load, failing when one leaves out a source's table."""

from __future__ import annotations

import dataclasses
import json
from typing import Any

from sqlbuild._native import LoadPlanEntry, PlannerInputError, PlanOutput, plan_sqlload_project
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.constants import DUCKDB_BACKED_ADAPTERS, SOURCE_LOADS
from sqlbuild.executor.load_sessions.main._load_config import load_config
from sqlbuild.executor.load_sessions.main._refuse_locked_load_settings import (
    refuse_locked_load_settings,
)
from sqlbuild.executor.loads._helpers.tables import (
    missing_help,
    missing_message,
    required_tables,
    selected_tables,
)
from sqlbuild.executor.loads.constants import (
    LOAD_LISTED_LATER,
    MISSING_LOAD_TABLE_CODE,
    NO_WINDOW,
)
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.executor.loads.models import LoadProject
from sqlbuild.executor.loads.types import SqlloadWindow


def plan_loads(
    *,
    plan: PlanOutput,
    projects: dict[str, tuple[str, str]],
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    base_connection: Any,
    database: str | None,
    loader_connection_config: dict[str, object] | None = None,
    deferred: frozenset[str] = frozenset(),
    rebuild_allowed: bool = False,
    window: SqlloadWindow = NO_WINDOW,
) -> PlanOutput:
    """`plan` with each load's SQLLoad plan, a cursor load's in `window`; `deferred` lists later."""
    if not plan.load_entries:
        return plan
    config: dict[str, object] = load_config(
        adapter=adapter,
        connection_config=connection_config,
        loader_connection_config=loader_connection_config,
    )
    _ = refuse_locked_load_settings(adapter=adapter, config=config)
    opened: Any = None
    if base_connection is None and adapter.adapter_name in DUCKDB_BACKED_ADAPTERS:
        opened = adapter.connect(dict(connection_config))
    try:
        entries: tuple[LoadPlanEntry, ...] = tuple(
            dataclasses.replace(entry, plan_lines=(LOAD_LISTED_LATER,))
            if entry.name in deferred
            else _planned_entry(
                entry=entry,
                plan=plan,
                project=LoadProject(*projects[entry.name]),
                sessions=load_sessions(
                    session=projects[entry.name][1],
                    adapter=adapter,
                    connection_config=config,
                    base_connection=base_connection if opened is None else opened,
                    database=database,
                    loads=SOURCE_LOADS,
                ),
                run=(rebuild_allowed, window if entry.cursor else NO_WINDOW),
            )
            for entry in plan.load_entries
        )
    finally:
        if opened is not None:
            adapter.close(opened)
    return dataclasses.replace(plan, load_entries=entries)


def _planned_entry(
    *,
    entry: LoadPlanEntry,
    plan: PlanOutput,
    project: LoadProject,
    sessions: dict[str, dict[str, object]],
    run: tuple[bool, SqlloadWindow],
) -> LoadPlanEntry:
    planned: dict[str, Any] = json.loads(
        plan_sqlload_project(
            project=project.text,
            sessions=sessions,
            plan=(
                selected_tables(entry=entry, source_map=plan.source_map),
                required_tables(entry=entry, source_map=plan.source_map),
                ((entry.is_reload, run[0]), run[1]),
            ),
        )
    )
    if planned["missing"]:
        raise PlannerInputError(
            missing_message(load=entry.name, missing=planned["missing"], planned=planned["tables"]),
            code=MISSING_LOAD_TABLE_CODE,
            help=missing_help(lines=planned["lines"]),
        )
    return dataclasses.replace(
        entry, plan_lines=tuple(planned["lines"]), plan_ready=planned["ready"]
    )
