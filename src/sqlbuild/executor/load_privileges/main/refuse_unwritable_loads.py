"""The plan with each load the load identity can't write refused, checked on its own connection."""

from __future__ import annotations

import dataclasses

from sqlbuild._native import PlanOutput, PlanWarning
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.executor.load_privileges._helpers.plan_loads import (
    checked_verdicts,
    planned_destinations,
    refusal,
    refused,
)
from sqlbuild.executor.load_sessions.constants import DUCKDB_BACKED_ADAPTERS
from sqlbuild.executor.load_sessions.main._load_config import load_config
from sqlbuild.executor.load_sessions.main._load_identity import load_identity


def refuse_unwritable_loads(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    loader_connection_config: dict[str, object] | None,
    database: str | None = None,
) -> PlanOutput:
    """`plan` with a refusal on each load the load identity definitely can't write."""

    destinations: dict[str, tuple[LoadDestination, ...]] = planned_destinations(
        plan=plan, database=database
    )
    wanted: dict[LoadDestination, None] = {}
    for group in destinations.values():
        wanted.update(dict.fromkeys(group))
    checks: bool = type(adapter).check_load_privileges is not StrictAdapter.check_load_privileges
    if not wanted or not checks or adapter.adapter_name in DUCKDB_BACKED_ADAPTERS:
        return plan
    config: dict[str, object] = load_config(
        adapter=adapter,
        connection_config=connection_config,
        loader_connection_config=loader_connection_config,
    )
    verdicts: dict[LoadDestination, LoadPrivilegeVerdict] = checked_verdicts(
        adapter=adapter, config=config, wanted=tuple(wanted)
    )
    identity: str = load_identity(connection_config=config)
    refusals: dict[str, PlanWarning | None] = {}
    for name, group in destinations.items():
        named: tuple[LoadPrivilegeVerdict, ...] = tuple(
            verdicts[item] for item in group if item in verdicts
        )
        refusals[name] = refusal(name=name, verdicts=named, identity=identity)
    return dataclasses.replace(
        plan,
        source_load_entries=tuple(
            refused(entry=entry, refusal=refusals.get(entry.name))
            for entry in plan.source_load_entries
        ),
        load_entries=tuple(
            refused(entry=entry, refusal=refusals.get(entry.name)) for entry in plan.load_entries
        ),
    )
