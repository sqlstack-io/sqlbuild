"""A worker build gives up a node's write claim once nothing in the build still reads it."""

from __future__ import annotations

import pytest

from tests.unit.src.sqlbuild.executor.build.classes._test_types import (
    ClaimReleaseBuildTestCase,
    HeldReaderClaimsTestCase,
)
from tests.unit.src.sqlbuild.executor.build.classes.helpers import (
    claims_while_held_reader_runs,
    run_claim_release_build,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClaimReleaseBuildTestCase(
            description="the failed node and its blocked descendant are released while unrelated work runs",
            upstream={"orders": (), "customers": (), "order_totals": ("orders", "customers")},
            failing="orders",
            slow="customers",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={"orders": True, "order_totals": True, "customers": False},
        ),
        ClaimReleaseBuildTestCase(
            description="a failed node an end audit still reads keeps its claim; its blocked descendant doesn't",
            upstream={"orders": (), "customers": (), "order_totals": ("orders", "customers")},
            failing="orders",
            slow="customers",
            end_audit_reads=frozenset({"orders"}),
            existing_models=frozenset({"orders"}),
            expected_released={"order_totals": True, "customers": False},
        ),
        ClaimReleaseBuildTestCase(
            description="a succeeded node stays claimed while an in-run reader of it still runs",
            upstream={"orders": (), "customers": (), "customer_totals": ("customers",)},
            failing="orders",
            slow="customer_totals",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={"orders": True, "customers": False, "customer_totals": False},
        ),
        ClaimReleaseBuildTestCase(
            description="loads ingress ran or skipped are given up before the build unless an in-run reader needs them",
            upstream={
                "raw_customers": (),
                "raw_orders": (),
                "raw_payments": (),
                "orders": ("raw_orders",),
            },
            failing="",
            slow="orders",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={
                "raw_customers": True,
                "raw_payments": True,
                "raw_orders": False,
                "orders": False,
            },
            ingress_loaded=frozenset({"raw_customers", "raw_orders"}),
            ingress_skipped=frozenset({"raw_payments"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failure_mid_build_when_dependents_are_blocked_then_their_claims_are_released_at_once(
    test_case: ClaimReleaseBuildTestCase,
) -> None:
    assert run_claim_release_build(test_case) == test_case.expected_released, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        ClaimReleaseBuildTestCase(
            description="orders stay claimed while totals read them through a left-out view",
            upstream={
                "orders": (),
                "order_view": ("orders",),
                "order_totals": ("order_view",),
                "customers": (),
            },
            failing="",
            slow="order_totals",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={"customers": True, "orders": False, "order_totals": False},
            left_out=frozenset({"order_view"}),
        ),
        ClaimReleaseBuildTestCase(
            description="orders stay claimed through two left-out views",
            upstream={
                "orders": (),
                "order_view": ("orders",),
                "order_lines": ("order_view",),
                "order_totals": ("order_lines",),
                "customers": (),
            },
            failing="",
            slow="order_totals",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={"customers": True, "orders": False, "order_totals": False},
            left_out=frozenset({"order_view", "order_lines"}),
        ),
        ClaimReleaseBuildTestCase(
            description="a load ingress ran stays claimed while totals read it through a left-out view",
            upstream={
                "raw_orders": (),
                "order_view": ("raw_orders",),
                "order_totals": ("order_view",),
                "customers": (),
            },
            failing="",
            slow="order_totals",
            end_audit_reads=frozenset(),
            existing_models=frozenset(),
            expected_released={"customers": True, "raw_orders": False, "order_totals": False},
            ingress_loaded=frozenset({"raw_orders"}),
            left_out=frozenset({"order_view"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_reader_behind_left_out_views_when_it_runs_then_what_it_reads_stays_claimed(
    test_case: ClaimReleaseBuildTestCase,
) -> None:
    assert run_claim_release_build(test_case) == test_case.expected_released, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        HeldReaderClaimsTestCase(
            description="totals still reading orders through a view whose other read failed",
            upstream={
                "orders": (),
                "raw_orders": (),
                "order_view": ("orders", "raw_orders"),
                "order_totals": ("order_view",),
            },
            selected=frozenset({"orders", "order_totals"}),
            reader="order_totals",
            failing="raw_orders",
            expected_while_running=(),
            expected_after=("model:order_totals", "model:order_view", "model:orders"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_reader_held_back_while_it_runs_when_its_view_fails_then_what_it_reads_stays_claimed(
    test_case: HeldReaderClaimsTestCase,
) -> None:
    assert claims_while_held_reader_runs(test_case) == (
        test_case.expected_while_running,
        test_case.expected_after,
    )
