from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import SnowflakeTypeWideningTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTypeWideningTestCase(
            description="more integer digits at the same scale alter in place",
            stored_type="NUMBER(1,0)",
            widened_type="DECIMAL(2,0)",
            expected_in_place=True,
        ),
        SnowflakeTypeWideningTestCase(
            description="more digits after the point need a rebuild",
            stored_type="NUMBER(2,1)",
            widened_type="DECIMAL(4,2)",
            expected_in_place=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_number_when_widening_then_only_a_same_scale_change_alters_in_place(
    test_case: SnowflakeTypeWideningTestCase,
) -> None:
    in_place: bool = SnowflakeAdapter().alters_column_types_in_place(
        connection=None,
        destination="ANALYTICS.MARTS.ORDERS",
        changes=(
            (
                ColumnInfo(name="AMOUNT", type=test_case.stored_type),
                ColumnInfo(name="AMOUNT", type=test_case.widened_type),
            ),
        ),
    )

    assert in_place == test_case.expected_in_place
