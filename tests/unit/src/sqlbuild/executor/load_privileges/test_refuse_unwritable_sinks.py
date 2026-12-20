from __future__ import annotations

import dataclasses

import pytest

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledResourceType,
    PlanOutput,
    SinkPlanEntry,
)
from sqlbuild.adapter.contract.types import LoadPrivilege
from sqlbuild.executor.load_privileges.main import refuse_unwritable_sinks as module
from sqlbuild.executor.load_privileges.types import SinkWrites
from tests.unit.src.sqlbuild.cli.output.main.plan.helpers import build_plan_output
from tests.unit.src.sqlbuild.executor.load_privileges._test_types import (
    RefuseUnwritableSinksTestCase,
)
from tests.unit.src.sqlbuild.executor.load_privileges.helpers import SinkCatalogAdapter

_SINKS: dict[str, SinkWrites] = {
    "orders.serving": (
        "serving",
        "postgres",
        {"user": "alpha"},
        ((None, "s", "orders"),),
        "append",
        False,
    ),
    "customers.serving": (
        "serving",
        "postgres",
        {"user": "alpha"},
        ((None, "s", "c"),),
        "append",
        False,
    ),
    "orders.archive": (
        "archive",
        "postgres",
        {"user": "beta"},
        ((None, "a", "orders"),),
        "append",
        False,
    ),
}
_PLAN: PlanOutput = dataclasses.replace(
    build_plan_output(),
    sink_entries=tuple(
        SinkPlanEntry(
            key=CompiledObjectKey(resource_type=CompiledResourceType.SINK, name=name),
            name=name,
            model=name.split(".")[0],
            sink=name.split(".")[1],
            action="reload",
            reload=True,
        )
        for name in _SINKS
    ),
)


@pytest.mark.parametrize(
    "test_case",
    [
        RefuseUnwritableSinksTestCase(
            description="each connection is checked once with its own config",
            readable=frozenset({"alpha", "beta"}),
            expected_refusals={
                "orders.serving": (
                    "N011",
                    "user: alpha lacks DELETE on table s.orders to deliver 'orders.serving'",
                ),
                "customers.serving": (None, None),
                "orders.archive": (
                    "N011",
                    "user: beta lacks DELETE on table a.orders to deliver 'orders.archive'",
                ),
            },
            expected_connected=("alpha", "beta"),
        ),
        RefuseUnwritableSinksTestCase(
            description="a connection whose catalog can't be read leaves its sinks unchecked",
            readable=frozenset({"alpha"}),
            expected_refusals={
                "orders.serving": (
                    "N011",
                    "user: alpha lacks DELETE on table s.orders to deliver 'orders.serving'",
                ),
                "customers.serving": (None, None),
                "orders.archive": (None, None),
            },
            expected_connected=("alpha", "beta"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sinks_on_two_connections_when_refusing_then_each_group_is_checked_on_its_own(
    monkeypatch: pytest.MonkeyPatch, test_case: RefuseUnwritableSinksTestCase
) -> None:
    adapter: SinkCatalogAdapter = SinkCatalogAdapter(
        readable=test_case.readable, lacking={"orders": (LoadPrivilege.DELETE,)}
    )
    monkeypatch.setattr(module, "checking_adapter", lambda *, kind: adapter)

    checked: PlanOutput = module.refuse_unwritable_sinks(plan=_PLAN, sinks=_SINKS)

    assert {
        entry.name: (
            getattr(entry.privilege_refusal, "code", None),
            getattr(entry.privilege_refusal, "message", None),
        )
        for entry in checked.sink_entries
    } == test_case.expected_refusals
    assert tuple(adapter.connected) == test_case.expected_connected
