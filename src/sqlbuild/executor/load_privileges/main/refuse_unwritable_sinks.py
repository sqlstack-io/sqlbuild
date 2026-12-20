"""The plan with each sink its connection's identity can't write refused, checked on it."""

from __future__ import annotations

import dataclasses
import itertools
from collections.abc import Mapping

from sqlbuild._native import PlanOutput, PlanWarning
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.executor.load_privileges._helpers.plan_loads import (
    checked_verdicts,
    node_refusals,
    refused,
)
from sqlbuild.executor.load_privileges._helpers.plan_sinks import (
    checking_adapter,
    sink_destinations,
)
from sqlbuild.executor.load_privileges.constants import SINK_PRIVILEGE_REFUSED_HELP
from sqlbuild.executor.load_privileges.types import SinkWrites
from sqlbuild.executor.load_sessions.main._load_identity import load_identity


def refuse_unwritable_sinks(*, plan: PlanOutput, sinks: Mapping[str, SinkWrites]) -> PlanOutput:
    """`plan` with each of `sinks` its connection's identity can't write refused, where checked."""

    refusals: dict[str, PlanWarning] = {}
    for destinations in sink_destinations(plan=plan, sinks=sinks).values():
        _, kind, config, _, _, _ = sinks[next(iter(destinations))]
        adapter: BaseAdapter | None = checking_adapter(kind=kind)
        wanted: tuple[LoadDestination, ...] = tuple(
            dict.fromkeys(itertools.chain.from_iterable(destinations.values()))
        )
        if adapter is None or not wanted:
            continue
        verdicts: dict[LoadDestination, LoadPrivilegeVerdict] = checked_verdicts(
            adapter=adapter, config=config, wanted=wanted
        )
        refusals |= node_refusals(
            destinations=destinations,
            verdicts=verdicts,
            identity=load_identity(connection_config=config),
            wording=("deliver", SINK_PRIVILEGE_REFUSED_HELP),
        )
    if not refusals:
        return plan
    return dataclasses.replace(
        plan,
        sink_entries=tuple(refused(entry=entry, refusals=refusals) for entry in plan.sink_entries),
    )
