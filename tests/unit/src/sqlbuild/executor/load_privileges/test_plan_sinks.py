from __future__ import annotations

import dataclasses

import pytest

from sqlbuild._native import CompiledObjectKey, CompiledResourceType, PlanOutput, SinkPlanEntry
from sqlbuild.adapter.contract.models import LoadDestination
from sqlbuild.adapter.contract.types import LoadPrivilege
from sqlbuild.executor.load_privileges._helpers.plan_sinks import (
    checking_adapter,
    sink_destinations,
)
from sqlbuild.executor.load_privileges.types import SinkWrites
from tests.unit.src.sqlbuild.cli.output.main.plan.helpers import build_plan_output
from tests.unit.src.sqlbuild.executor.load_privileges._test_types import (
    CheckingAdapterTestCase,
    SinkDestinationsTestCase,
)

_INSERT: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.INSERT})
_ENTRY: SinkPlanEntry = SinkPlanEntry(
    key=CompiledObjectKey(resource_type=CompiledResourceType.SINK, name="orders.serving"),
    name="orders.serving",
    model="orders",
    sink="serving",
    action="deliver",
)


@pytest.mark.parametrize(
    "test_case",
    [
        SinkDestinationsTestCase(
            description="an append needs only INSERT",
            write_strategy="append",
            reload=False,
            expected_needs=_INSERT,
        ),
        SinkDestinationsTestCase(
            description="a sink without a write strategy appends",
            write_strategy=None,
            reload=False,
            expected_needs=_INSERT,
        ),
        SinkDestinationsTestCase(
            description="a replace empties the table and inserts",
            write_strategy="replace",
            reload=False,
            expected_needs=_INSERT | {LoadPrivilege.DELETE},
        ),
        SinkDestinationsTestCase(
            description="a merge updates matched rows",
            write_strategy="merge",
            reload=False,
            expected_needs=_INSERT | {LoadPrivilege.UPDATE},
        ),
        SinkDestinationsTestCase(
            description="a reload is checked as one, which the adapter adds DELETE for",
            write_strategy="append",
            reload=True,
            expected_needs=_INSERT,
        ),
        SinkDestinationsTestCase(
            description="a delete_insert reads the keys it deletes",
            write_strategy="delete_insert",
            reload=False,
            expected_needs=_INSERT | {LoadPrivilege.DELETE, LoadPrivilege.SELECT},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_planned_sink_when_destinations_resolved_then_needs_follow_its_write_strategy(
    test_case: SinkDestinationsTestCase,
) -> None:
    sinks: dict[str, SinkWrites] = {
        "orders.serving": (
            "serving",
            "postgres",
            {},
            ((None, "public", "orders"),),
            test_case.write_strategy,
        ),
        "customers.serving": ("serving", "postgres", {}, ((None, "public", "customers"),), None),
    }
    plan: PlanOutput = dataclasses.replace(
        build_plan_output(),
        sink_entries=(dataclasses.replace(_ENTRY, reload=test_case.reload),),
    )

    destinations: dict[str, dict[str, tuple[LoadDestination, ...]]] = sink_destinations(
        plan=plan, sinks=sinks
    )

    assert destinations == {
        "serving": {
            "orders.serving": (
                LoadDestination(
                    database=None,
                    schema="public",
                    table="orders",
                    needs=test_case.expected_needs,
                    reload=test_case.reload,
                ),
            )
        }
    }


@pytest.mark.parametrize(
    "test_case",
    [
        CheckingAdapterTestCase(
            description="a Postgres connection is checked",
            kind="postgres",
            expected_checks=True,
        ),
        CheckingAdapterTestCase(
            description="a DuckDB connection is never checked",
            kind="duckdb",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="an adapter without a privilege check leaves the sink unchecked",
            kind="bigquery",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="a kind no adapter has leaves the sink unchecked",
            kind="not_an_adapter",
            expected_checks=False,
        ),
        CheckingAdapterTestCase(
            description="a connection without a kind leaves the sink unchecked",
            kind=None,
            expected_checks=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sink_connection_kind_when_resolving_its_checker_then_only_checking_adapters_check(
    test_case: CheckingAdapterTestCase,
) -> None:
    assert (checking_adapter(kind=test_case.kind) is not None) == test_case.expected_checks
