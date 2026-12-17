"""SQL Server tables get the index their block or connection sets, and refusals name the fix."""

from __future__ import annotations

import mssql_python
import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.sqlserver._helpers.table_index import columnstore_refusal, table_index
from tests.unit.src.sqlbuild.adapters.sqlserver._test_types import (
    SqlServerColumnstoreRefusalTestCase,
    SqlServerTableIndexSettingTestCase,
)

_COLUMNSTORE_SQL: str = (
    "BEGIN TRY CREATE CLUSTERED COLUMNSTORE INDEX sqb_columnstore ON [sales].[orders] END TRY "
    "BEGIN CATCH DROP TABLE [sales].[orders]; THROW; END CATCH"
)
_TIER_MESSAGE: str = (
    "'COLUMNSTORE' is not supported in this service tier of the database. See Books Online "
    "for more details on feature support in different service tiers of Windows Azure SQL "
    "Database."
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerColumnstoreRefusalTestCase(
            description="an Azure SQL tier below S3 refuses SQLBuild's columnstore index",
            sql=_COLUMNSTORE_SQL,
            error_args=(40536, _TIER_MESSAGE),
            expected_code="A720",
            expected_message="SQL Server refused the clustered columnstore index: "
            "'COLUMNSTORE' is not supported in this service tier of the database. See Books "
            "Online for more details on feature support in different service tiers of Windows "
            "Azure SQL Database.",
        ),
        SqlServerColumnstoreRefusalTestCase(
            description="the same tier error from a user's own statement keeps its message",
            sql="CREATE TABLE [sales].[order_cache] (order_id INT PRIMARY KEY NONCLUSTERED) "
            "WITH (MEMORY_OPTIMIZED = ON)",
            error_args=(40536, _TIER_MESSAGE),
            expected_code=None,
            expected_message=None,
        ),
        SqlServerColumnstoreRefusalTestCase(
            description="another failure of SQLBuild's index keeps its message",
            sql=_COLUMNSTORE_SQL,
            error_args=(1105, "Could not allocate space for object 'sales.orders'."),
            expected_code=None,
            expected_message=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_statement_when_classifying_then_columnstore_refusals_name_the_fix(
    test_case: SqlServerColumnstoreRefusalTestCase,
) -> None:
    refusal: AdapterUserError | None = columnstore_refusal(
        error=mssql_python.ProgrammingError(
            "Statement failed", test_case.error_args[1], native_error=test_case.error_args[0]
        ),
        sql=test_case.sql,
    )

    assert getattr(refusal, "code", None) == test_case.expected_code
    assert getattr(refusal, "message", None) == test_case.expected_message


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerTableIndexSettingTestCase(
            description="a connection without table_index gives model tables columnstore",
            config={"host": "db"},
            expected_outcome="clustered_columnstore",
        ),
        SqlServerTableIndexSettingTestCase(
            description="a connection can make heap the default",
            config={"host": "db", "table_index": "heap"},
            expected_outcome="heap",
        ),
        SqlServerTableIndexSettingTestCase(
            description="a misspelled index is refused",
            config={"host": "db", "table_index": "columnstore"},
            expected_outcome="SQL Server connection setting table_index must be "
            "'clustered_columnstore' or 'heap', not 'columnstore'",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_config_when_reading_table_index_then_it_is_a_named_index(
    test_case: SqlServerTableIndexSettingTestCase,
) -> None:
    try:
        outcome: str = table_index(test_case.config)
    except AdapterUserError as error:
        outcome = error.message

    assert outcome == test_case.expected_outcome


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
