from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.snowflake._helpers.governance import ddl_attachments
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeRebuildLossesTestCase,
    SnowflakeTypeWideningTestCase,
)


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


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRebuildLossesTestCase(
            description="no policy or tag on the table",
            ddl="create or replace TABLE ARRIVALS (\n\tORDER_ID NUMBER(38,0),\n\tAMOUNT NUMBER(2,1)\n);",
            expected_losses=(),
        ),
        SnowflakeRebuildLossesTestCase(
            description="policies and tags the role can see are named with their column",
            ddl=(
                "create or replace TABLE ARRIVALS (\n"
                "\tORDER_ID NUMBER(38,0) WITH TAG (DB.GOV.PII='yes'),\n"
                '\t"Amount" NUMBER(2,1) WITH MASKING POLICY DB.GOV.MASK_AMOUNT USING ("Amount", '
                "ORDER_ID)\n"
                ") WITH ROW ACCESS POLICY DB.GOV.ROWS_ALL ON (ORDER_ID)\n"
                " WITH TAG (DB.GOV.PII='a ) b')\n;"
            ),
            expected_losses=(
                "tags (DB.GOV.PII='yes') on column ORDER_ID",
                'masking policy DB.GOV.MASK_AMOUNT on column "Amount"',
                "row access policy DB.GOV.ROWS_ALL",
                "tags (DB.GOV.PII='a ) b')",
            ),
        ),
        SnowflakeRebuildLossesTestCase(
            description="a policy kind beyond access control, such as storage lifecycle, is named",
            ddl=(
                "create or replace TABLE ARRIVALS (\n\tCREATED_AT TIMESTAMP_NTZ(9)\n"
                ") WITH STORAGE LIFECYCLE POLICY DB.GOV.EXPIRE_OLD ON (CREATED_AT)\n;"
            ),
            expected_losses=("storage lifecycle policy DB.GOV.EXPIRE_OLD",),
        ),
        SnowflakeRebuildLossesTestCase(
            description="policies and tags the role cannot see are still reported",
            ddl=(
                "create or replace TABLE ARRIVALS (\n"
                "\tORDER_ID NUMBER(38,0) WITH TAG (#UNKNOWN_TAG='#UNKNOWN_VALUE'),\n"
                "\tAMOUNT NUMBER(2,1) WITH MASKING POLICY #unknown_policy\n"
                ") WITH ROW ACCESS POLICY #unknown_policy\n"
                " WITH TAG (#UNKNOWN_TAG='#UNKNOWN_VALUE')\n;"
            ),
            expected_losses=(
                "tags on column ORDER_ID this role cannot see",
                "a masking policy on column AMOUNT this role cannot see",
                "a row access policy this role cannot see",
                "tags this role cannot see",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_table_ddl_when_rebuilding_then_its_own_policies_and_tags_are_losses(
    test_case: SnowflakeRebuildLossesTestCase,
) -> None:
    assert ddl_attachments(test_case.ddl) == test_case.expected_losses
