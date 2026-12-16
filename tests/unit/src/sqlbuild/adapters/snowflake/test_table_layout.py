from __future__ import annotations

from unittest.mock import patch

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.constants import PHYSICAL_STORAGE_CONFIG_KEY
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import TableLayoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutTestCase(
            description="no layout",
            layout={},
            expected_sql="CREATE OR REPLACE TABLE analytics.orders COPY GRANTS AS SELECT 1 AS order_id",
        ),
        TableLayoutTestCase(
            description="clustering expressions and an option",
            layout={
                "cluster_by": ["to_date(ordered_at)", "customer_id"],
                "options": {"max_data_extension_time_in_days": 7},
            },
            expected_sql=(
                "CREATE OR REPLACE TABLE analytics.orders"
                " CLUSTER BY (to_date(ordered_at), customer_id) MAX_DATA_EXTENSION_TIME_IN_DAYS = 7"
                " COPY GRANTS AS SELECT 1 AS order_id"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_layout_when_creating_table_then_snowflake_table_clauses_result(
    test_case: TableLayoutTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    with patch.object(adapter, "execute") as execute:
        adapter.create_table_as(
            connection=object(),
            destination="analytics.orders",
            sql="SELECT 1 AS order_id",
            config={"table_type": "permanent", PHYSICAL_STORAGE_CONFIG_KEY: test_case.layout},
            statement_recorder=StatementRecorder(),
        )

    assert str(execute.call_args.kwargs["sql"]) == test_case.expected_sql
