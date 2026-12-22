from __future__ import annotations

import pytest

from sqlbuild.executor.loads.main._routes_summary import routes_summary
from sqlbuild.executor.loads.models import LoadedTable
from tests.unit.src.sqlbuild.executor.loads.main._test_types import RoutesSummaryTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        RoutesSummaryTestCase(
            description="every table in place is said once",
            routes=("in place", "in place", None),
            expected_summary="in place",
        ),
        RoutesSummaryTestCase(
            description="mixed routes count each, in the order the tables loaded",
            routes=("through the loader", "in place", "through the loader"),
            expected_summary="2 through the loader, 1 in place",
        ),
        RoutesSummaryTestCase(
            description="no routed table says nothing",
            routes=(None,),
            expected_summary=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_s_tables_when_summarising_routes_then_each_route_is_named_once(
    test_case: RoutesSummaryTestCase,
) -> None:
    tables: tuple[LoadedTable, ...] = tuple(
        LoadedTable(f"t{index}", 1, None, (), retryable=False, route=route)
        for index, route in enumerate(test_case.routes)
    )

    assert routes_summary(tables=tables) == test_case.expected_summary
