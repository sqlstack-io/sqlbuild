"""The destinations a plan's loads write, and the refusal of a load its identity can't write."""

from __future__ import annotations

import dataclasses
import logging
from typing import Any

from sqlbuild._native import (
    LoadPlanEntry,
    PlanOutput,
    PlanWarning,
    SinkPlanEntry,
    SourceEntry,
    SourceLoadPlanEntry,
    WarningSeverity,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.executor.load_privileges.constants import LOAD_PRIVILEGE_REFUSED_CODE, WRITE_NEEDS

_LOGGER: logging.Logger = logging.getLogger("sqlbuild.load_privileges")


def planned_destinations(
    *, plan: PlanOutput, database: str | None
) -> dict[str, tuple[LoadDestination, ...]]:
    """Each planned loader's and load's destinations; only load nodes default to `database`."""

    destinations: dict[str, tuple[LoadDestination, ...]] = {}
    for loader in plan.source_load_entries:
        source: SourceEntry | None = plan.source_map.get(loader.name)
        if source is not None and source.write_strategy is not None:
            destinations[loader.name] = _destinations(
                sources=(source,), database=None, reload=loader.is_reload
            )
    for load in plan.load_entries:
        sources: tuple[SourceEntry, ...] = (
            tuple(source for source in plan.source_map.values() if source.load == load.name)
            if load.every_table
            else tuple(plan.source_map[name] for name in load.sources)
        )
        destinations[load.name] = _destinations(
            sources=sources, database=database, reload=load.is_reload
        )
    return destinations


def _destinations(
    *, sources: tuple[SourceEntry, ...], database: str | None, reload: bool
) -> tuple[LoadDestination, ...]:
    return tuple(
        LoadDestination(
            database=source.database or database,
            schema=source.schema,
            table=source.table or source.name,
            needs=WRITE_NEEDS[source.write_strategy],
            reload=reload,
        )
        for source in sources
        if source.schema is not None
    )


def checked_verdicts(
    *, adapter: BaseAdapter, config: dict[str, object], wanted: tuple[LoadDestination, ...]
) -> dict[LoadDestination, LoadPrivilegeVerdict]:
    """Each destination's verdict, or none when the catalog can't be read."""

    try:
        connection: Any = adapter.connect(dict(config))
        try:
            checked: tuple[LoadPrivilegeVerdict, ...] = adapter.check_load_privileges(
                connection=connection, destinations=wanted
            )
        finally:
            adapter.close(connection)
    except Exception as error:  # noqa: BLE001 - a catalog that can't be read leaves every load unchecked.
        _LOGGER.info("load privileges not checked: %s", error)
        return {}
    return {verdict.destination: verdict for verdict in checked}


def node_refusals(
    *,
    destinations: dict[str, tuple[LoadDestination, ...]],
    verdicts: dict[LoadDestination, LoadPrivilegeVerdict],
    identity: str,
    wording: tuple[str, str],
) -> dict[str, PlanWarning]:
    """Each node's refusal, worded as `(action, help)`, when its identity lacks what's needed."""

    action, help_text = wording

    refusals: dict[str, PlanWarning] = {}
    for name, group in destinations.items():
        lacks: dict[str, None] = {}
        for item in group:
            verdict: LoadPrivilegeVerdict | None = verdicts.get(item)
            for privilege, on in verdict.missing if verdict is not None else ():
                lacks[f"{privilege.value} on {on}"] = None
        if lacks:
            refusals[name] = PlanWarning(
                model_name=name,
                severity=WarningSeverity.ERROR,
                message=f"{identity} lacks {', '.join(lacks)} to {action} '{name}'",
                code=LOAD_PRIVILEGE_REFUSED_CODE,
                help=help_text,
            )
    return refusals


def refused[EntryT: (LoadPlanEntry, SourceLoadPlanEntry, SinkPlanEntry)](
    *, entry: EntryT, refusals: dict[str, PlanWarning]
) -> EntryT:
    """`entry`, carrying its refusal when it has one."""

    refusal: PlanWarning | None = refusals.get(entry.name)
    return entry if refusal is None else dataclasses.replace(entry, privilege_refusal=refusal)
