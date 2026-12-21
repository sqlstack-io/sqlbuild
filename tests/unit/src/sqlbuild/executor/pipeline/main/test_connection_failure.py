from __future__ import annotations

from typing import cast

import pytest
from dagnet.runtime.execution_limits.exceptions import (
    ExecutionDurationLimitError,
    ItemTimeoutError,
)

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.pipeline.exceptions import WarehouseConnectionError
from sqlbuild.executor.pipeline.main.raise_warehouse_connection_failure import (
    raise_warehouse_connection_failure,
)
from tests.unit.src.sqlbuild.executor.pipeline.main._test_types import ConnectionFailureTestCase


class _OrdersWarehouse:
    adapter_name: str = "orders-warehouse"


@pytest.mark.parametrize(
    "test_case",
    [
        ConnectionFailureTestCase(
            description="a build deadline raised in the dagnet runtime keeps its own code",
            error=ExecutionDurationLimitError(
                target_name="dev", max_duration="10m", remediation=None
            ),
            expected_type=ExecutionDurationLimitError,
        ),
        ConnectionFailureTestCase(
            description="an item time limit raised in the dagnet runtime keeps its own code",
            error=ItemTimeoutError(kind="Test", name="orders_unique", limit="30s"),
            expected_type=ItemTimeoutError,
        ),
        ConnectionFailureTestCase(
            description="a driver error becomes a coded connection failure",
            error=RuntimeError("connection refused"),
            expected_type=WarehouseConnectionError,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_error_when_it_is_raised_then_only_uncoded_errors_are_wrapped(
    test_case: ConnectionFailureTestCase,
) -> None:
    with pytest.raises(Exception) as raised:
        raise_warehouse_connection_failure(
            adapter=cast(BaseAdapter, _OrdersWarehouse()), error=test_case.error
        )

    assert type(raised.value) is test_case.expected_type
