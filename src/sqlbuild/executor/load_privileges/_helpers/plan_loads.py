"""The destinations a plan's loads write, and the refusal of a load its identity can't write."""

from __future__ import annotations

import dataclasses

from sqlbuild._native import (
    LoadPlanEntry,
    PlanOutput,
    PlanWarning,
    SourceEntry,
    SourceLoadPlanEntry,
    WarningSeverity,
)
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.executor.load_privileges.constants import LOAD_PRIVILEGE_REFUSED_CODE, WRITE_NEEDS


def planned_destinations(*, plan: PlanOutput) -> dict[str, tuple[LoadDestination, ...]]:
    """Each planned SQLLoad loader's and load's destinations, by node name; self-managed aside."""

    destinations: dict[str, tuple[LoadDestination, ...]] = {}
    for loader in plan.source_load_entries:
        source: SourceEntry | None = plan.source_map.get(loader.name)
        if source is not None and source.write_strategy is not None:
            destinations[loader.name] = _destinations(sources=(source,))
    for load in plan.load_entries:
        destinations[load.name] = _destinations(sources=_load_sources(entry=load, plan=plan))
    return destinations


def refusal(
    *,
    name: str,
    verdicts: tuple[LoadPrivilegeVerdict, ...],
    identity: str,
) -> PlanWarning | None:
    """The refusal of node `name` when its identity lacks anything `verdicts` name, else `None`."""

    missing: dict[str, None] = {}
    for verdict in verdicts:
        for privilege, on in verdict.missing:
            missing[f"{privilege.value} on {on}"] = None
    if not missing:
        return None
    return PlanWarning(
        model_name=name,
        severity=WarningSeverity.ERROR,
        message=f"{identity} lacks {', '.join(missing)} to load '{name}'",
        code=LOAD_PRIVILEGE_REFUSED_CODE,
        help=(
            "Loads write through the target's `loader_connection`, or its `connection` when it "
            "sets none. Grant the missing privileges, or set `loader_connection` to a connection "
            "whose role can write these tables."
        ),
    )


def refused[EntryT: (LoadPlanEntry, SourceLoadPlanEntry)](
    *, entry: EntryT, refusal: PlanWarning | None
) -> EntryT:
    """`entry`, carrying `refusal` when there is one."""

    return entry if refusal is None else dataclasses.replace(entry, privilege_refusal=refusal)


def _load_sources(*, entry: LoadPlanEntry, plan: PlanOutput) -> tuple[SourceEntry, ...]:
    if not entry.every_table:
        return tuple(plan.source_map[name] for name in entry.sources)
    return tuple(source for source in plan.source_map.values() if source.load == entry.name)


def _destinations(*, sources: tuple[SourceEntry, ...]) -> tuple[LoadDestination, ...]:
    return tuple(
        LoadDestination(
            database=source.database,
            schema=source.schema,
            table=source.table or source.name,
            needs=WRITE_NEEDS[source.write_strategy],
        )
        for source in sources
        if source.schema is not None
    )
