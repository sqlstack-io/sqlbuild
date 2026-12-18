from __future__ import annotations

import dataclasses

import pytest

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledResourceType,
    LoadPlanEntry,
    PlanOutput,
    SourceEntry,
    SourceWriteStrategy,
)
from sqlbuild.adapter.contract.models import LoadDestination
from sqlbuild.executor.load_privileges._helpers.plan_loads import planned_destinations
from tests.unit.src.sqlbuild.cli.output.main.plan.helpers import (
    build_plan_output,
    build_source_load_entry,
)
from tests.unit.src.sqlbuild.executor.load_privileges._test_types import (
    PlannedDestinationsTestCase,
)

_PLAN: PlanOutput = dataclasses.replace(
    build_plan_output(
        source_load_entries=(
            build_source_load_entry(name="events", write_strategy=SourceWriteStrategy.APPEND),
        )
    ),
    load_entries=(
        LoadPlanEntry(
            key=CompiledObjectKey(resource_type=CompiledResourceType.SOURCE, name="crm"),
            name="crm",
            fingerprint="f",
            sources=("accounts", "deals"),
            every_table=False,
        ),
    ),
    source_map={
        "events": SourceEntry(
            name="events", schema="raw", write_strategy=SourceWriteStrategy.APPEND
        ),
        "accounts": SourceEntry(name="accounts", schema="crm"),
        "deals": SourceEntry(name="deals", schema="crm", database="other", table="deal_rows"),
    },
)


@pytest.mark.parametrize(
    "test_case",
    [
        PlannedDestinationsTestCase(
            description="a loader writes unqualified names into its connection's database",
            plan=_PLAN,
            node="events",
            expected_destinations=((None, "raw", "events"),),
        ),
        PlannedDestinationsTestCase(
            description="a load node writes into the target database unless its source names one",
            plan=_PLAN,
            node="crm",
            expected_destinations=(("analytics", "crm", "accounts"), ("other", "crm", "deal_rows")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_planned_load_when_destinations_resolved_then_database_matches_its_writes(
    test_case: PlannedDestinationsTestCase,
) -> None:
    destinations: dict[str, tuple[LoadDestination, ...]] = planned_destinations(
        plan=test_case.plan, database="analytics"
    )

    assert (
        tuple((d.database, d.schema, d.table) for d in destinations[test_case.node])
        == test_case.expected_destinations
    )
