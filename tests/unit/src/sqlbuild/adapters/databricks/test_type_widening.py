from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from tests.unit.src.sqlbuild.adapters.databricks._test_types import DatabricksTypeWideningTestCase
from tests.unit.src.sqlbuild.adapters.databricks.helpers import (
    FakeDatabricksMetadataConnection,
    FakeDatabricksMetadataCursor,
)

_SQL: str = "SHOW TBLPROPERTIES main.mart.orders ('delta.enableTypeWidening')"


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksTypeWideningTestCase(
            description="a table that enables type widening widens in place",
            property_rows=(("delta.enableTypeWidening", "true"),),
            expected_in_place=True,
            expected_sql=_SQL,
        ),
        DatabricksTypeWideningTestCase(
            description="a table without the property is rebuilt, never given it",
            property_rows=(
                (
                    "delta.enableTypeWidening",
                    "Table main.mart.orders does not have property: delta.enableTypeWidening",
                ),
            ),
            expected_in_place=False,
            expected_sql=_SQL,
        ),
        DatabricksTypeWideningTestCase(
            description="a table that turned type widening off is rebuilt",
            property_rows=(("delta.enableTypeWidening", "false"),),
            expected_in_place=False,
            expected_sql=_SQL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_delta_table_when_widening_a_decimal_then_the_property_decides_in_place(
    test_case: DatabricksTypeWideningTestCase,
) -> None:
    cursor: FakeDatabricksMetadataCursor = FakeDatabricksMetadataCursor(
        rows=list(test_case.property_rows)
    )

    in_place: bool = DatabricksAdapter().alters_column_types_in_place(
        connection=FakeDatabricksMetadataConnection((cursor,)),
        destination="main.mart.orders",
        changes=(
            (ColumnInfo(name="amount", type="DECIMAL(2,1)"), ColumnInfo("amount", "DECIMAL(4,2)")),
        ),
    )

    assert (in_place, cursor.executed_sql, cursor.closed) == (
        test_case.expected_in_place,
        test_case.expected_sql,
        True,
    )
