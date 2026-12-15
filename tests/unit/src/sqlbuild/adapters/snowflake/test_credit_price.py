from __future__ import annotations

from collections import Counter
from datetime import UTC, datetime, timedelta
from decimal import Decimal
from pathlib import Path

import duckdb
import pytest

from sqlbuild.adapters.snowflake._helpers.cost import list_price, resolve_credit_price
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.snowflake.constants import ACCOUNT_SQL, RATE_SHEET_SQL
from sqlbuild.adapters.snowflake.models import CreditPrice
from sqlbuild.cost.models import RunCostSummary
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    AddedCostColumnsTestCase,
    ConfiguredPriceTestCase,
    CreditPriceCacheTestCase,
    CreditPriceLookupsTestCase,
    CreditPriceTestCase,
    ListPriceTestCase,
)
from tests.unit.src.sqlbuild.adapters.snowflake.helpers import (
    FakeCostAccount,
    FakeCostCollect,
    role_account_row,
)

_DAY: datetime = datetime(2026, 11, 24, 9, tzinfo=UTC)
_GRANTED: tuple[object, ...] = (Decimal("1.73"), "USD")


@pytest.mark.parametrize(
    "test_case",
    [
        CreditPriceTestCase(
            description="the rate sheet's price, when the role can read it",
            account_row=("ORDERS01", "AWS_EU_CENTRAL_1"),
            rate_sheet_row=(Decimal("2.73"), "USD"),
            rate_sheet_error=False,
            expected_price="2.73",
            expected_source="rate_sheet",
        ),
        CreditPriceTestCase(
            description="no permission on the rate sheet falls through to the region's list price",
            account_row=("ORDERS02", "PUBLIC.AWS_EU_CENTRAL_1"),
            rate_sheet_row=None,
            rate_sheet_error=True,
            expected_price="3.90",
            expected_source="list_price",
        ),
        CreditPriceTestCase(
            description="a rate sheet in another currency isn't used",
            account_row=("ORDERS03", "AWS_US_WEST_2"),
            rate_sheet_row=(Decimal("2.10"), "EUR"),
            rate_sheet_error=False,
            expected_price="3.00",
            expected_source="list_price",
        ),
        CreditPriceTestCase(
            description="a region missing from the table is priced as US East",
            account_row=("ORDERS04", "AWS_ME_CENTRAL_1"),
            rate_sheet_row=None,
            rate_sheet_error=False,
            expected_price="3.00",
            expected_source="list_price",
        ),
        CreditPriceTestCase(
            description="an account that can't be read gets the US East list price",
            account_row=None,
            rate_sheet_row=None,
            rate_sheet_error=True,
            expected_price="3.00",
            expected_source="list_price",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_account_when_pricing_a_credit_then_rate_sheet_then_list_price(
    test_case: CreditPriceTestCase, tmp_path: Path
) -> None:
    account: FakeCostAccount = FakeCostAccount(
        account_row=test_case.account_row,
        rate_sheet_row=test_case.rate_sheet_row,
        rate_sheet_error=test_case.rate_sheet_error,
    )

    price: CreditPrice = resolve_credit_price(connection=account, cache_dir=tmp_path, now=_DAY)

    assert (price.usd_per_credit, price.source) == (
        Decimal(test_case.expected_price),
        test_case.expected_source,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ListPriceTestCase(
            description="Enterprise in London",
            region="AWS_EU_WEST_2",
            edition="ENTERPRISE",
            expected_price="4.00",
        ),
        ListPriceTestCase(
            description="Standard in Tokyo",
            region="AWS_AP_NORTHEAST_1",
            edition="STANDARD",
            expected_price="2.85",
        ),
        ListPriceTestCase(
            description="Business Critical on Azure West Europe",
            region="AZURE_WESTEUROPE",
            edition="BUSINESS_CRITICAL",
            expected_price="5.20",
        ),
        ListPriceTestCase(
            description="an unknown edition reads as Enterprise",
            region="GCP_US_CENTRAL1",
            edition="VPS",
            expected_price="3.00",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_region_and_edition_when_reading_the_list_price_then_matches_the_table(
    test_case: ListPriceTestCase,
) -> None:
    price: CreditPrice = list_price(region=test_case.region, edition=test_case.edition)

    assert (price.usd_per_credit, price.source) == (Decimal(test_case.expected_price), "list_price")


@pytest.mark.parametrize(
    "test_case",
    [
        CreditPriceCacheTestCase(
            description="a second lookup the same day reuses the first price",
            first_rate="2.40",
            second_rate="9.99",
            expected_price="2.40",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_price_kept_for_the_day_when_pricing_again_then_the_rate_sheet_is_not_read(
    test_case: CreditPriceCacheTestCase, tmp_path: Path
) -> None:
    first: FakeCostAccount = FakeCostAccount(
        account_row=("ORDERS05", "AWS_US_EAST_1"),
        rate_sheet_row=(Decimal(test_case.first_rate), "USD"),
        rate_sheet_error=False,
    )
    again: FakeCostAccount = FakeCostAccount(
        account_row=("ORDERS05", "AWS_US_EAST_1"),
        rate_sheet_row=(Decimal(test_case.second_rate), "USD"),
        rate_sheet_error=False,
    )
    _ = resolve_credit_price(connection=first, cache_dir=tmp_path, now=_DAY)

    price: CreditPrice = resolve_credit_price(connection=again, cache_dir=tmp_path, now=_DAY)

    assert price.usd_per_credit == Decimal(test_case.expected_price)
    assert RATE_SHEET_SQL not in again.statements


@pytest.mark.parametrize(
    "test_case",
    [
        AddedCostColumnsTestCase(
            description="one ALTER ... ADD COLUMN IF NOT EXISTS per price column",
            database="analytics",
            schema="marts",
            expected_statements=[
                "ALTER TABLE analytics.marts._sqlbuild_resource_costs "
                "ADD COLUMN IF NOT EXISTS usd_per_credit VARCHAR",
                "ALTER TABLE analytics.marts._sqlbuild_resource_costs "
                "ADD COLUMN IF NOT EXISTS usd_per_credit_source VARCHAR",
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_when_rendering_added_cost_columns_then_one_alter_each(
    test_case: AddedCostColumnsTestCase,
) -> None:
    statements: list[str] = SnowflakeAdapter().render_add_resource_costs_columns_sql(
        database=test_case.database, schema=test_case.schema
    )

    assert statements == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        AddedCostColumnsTestCase(
            description="a new table is created with both price columns",
            database="analytics",
            schema="marts",
            expected_statements=[
                "estimated_usd VARCHAR, usd_per_credit VARCHAR, usd_per_credit_source VARCHAR, "
                "status VARCHAR NOT NULL"
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_new_table_when_creating_resource_costs_then_it_has_the_price_columns(
    test_case: AddedCostColumnsTestCase,
) -> None:
    sql: str = SnowflakeAdapter().render_create_resource_costs_table_sql(
        database=test_case.database, schema=test_case.schema
    )

    assert test_case.expected_statements[0] in sql


@pytest.mark.parametrize(
    "test_case",
    [
        AddedCostColumnsTestCase(
            description="an older table gains both columns once, however often they are added",
            database=None,
            schema="main",
            expected_statements=["usd_per_credit", "usd_per_credit_source"],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_from_before_prices_when_adding_columns_twice_then_both_exist_once(
    test_case: AddedCostColumnsTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    create: str = adapter.render_create_resource_costs_table_sql(
        database=test_case.database, schema=test_case.schema
    )
    older: str = create.replace(" usd_per_credit VARCHAR,", "").replace(
        " usd_per_credit_source VARCHAR,", ""
    )
    connection: duckdb.DuckDBPyConnection = duckdb.connect()
    _ = connection.execute(f"CREATE SCHEMA IF NOT EXISTS {test_case.schema}")
    _ = connection.execute(older.split(") DATA_RETENTION")[0] + ")")
    statements: list[str] = adapter.render_add_resource_costs_columns_sql(
        database=test_case.database, schema=test_case.schema
    )

    for statement in statements + statements:
        _ = connection.execute(statement)

    described: list[tuple[object, ...]] = connection.execute(
        f"DESCRIBE {test_case.schema}._sqlbuild_resource_costs"
    ).fetchall()
    names: Counter[str] = Counter(str(row[0]) for row in described)
    assert {column: names[column] for column in test_case.expected_statements} == dict.fromkeys(
        test_case.expected_statements, 1
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CreditPriceLookupsTestCase(
            description="a role refused the rate sheet doesn't get the price another role read",
            lookups=[
                (0, role_account_row("ORG_BILLING"), _GRANTED, False),
                (5, role_account_row("ANALYST"), None, True),
                (10, role_account_row("ORG_BILLING"), None, True),
            ],
            expected_results=[
                ("1.73", "rate_sheet", True),
                ("3.00", "list_price", True),
                ("1.73", "rate_sheet", False),
            ],
        ),
        CreditPriceLookupsTestCase(
            description="the secondary roles setting keeps its own price",
            lookups=[
                (0, role_account_row("ANALYST"), None, True),
                (5, role_account_row("ANALYST", "ALL"), _GRANTED, False),
                (10, role_account_row("ANALYST"), None, True),
            ],
            expected_results=[
                ("3.00", "list_price", True),
                ("1.73", "rate_sheet", True),
                ("3.00", "list_price", False),
            ],
        ),
        CreditPriceLookupsTestCase(
            description="accounts sharing a directory keep each other's prices",
            lookups=[
                (0, role_account_row("R", account="AB1"), _GRANTED, False),
                (5, role_account_row("R", account="CD2"), (Decimal("2.10"), "USD"), False),
                (10, role_account_row("R", account="AB1"), (Decimal("9.99"), "USD"), False),
            ],
            expected_results=[
                ("1.73", "rate_sheet", True),
                ("2.10", "rate_sheet", True),
                ("1.73", "rate_sheet", False),
            ],
        ),
        CreditPriceLookupsTestCase(
            description="a refusal is retried on the first collection an hour later",
            lookups=[
                (0, role_account_row("ANALYST"), None, True),
                (59, role_account_row("ANALYST"), _GRANTED, False),
                (61, role_account_row("ANALYST"), _GRANTED, False),
                (300, role_account_row("ANALYST"), (Decimal("9.99"), "USD"), False),
                (960, role_account_row("ANALYST"), (Decimal("2.00"), "USD"), False),
            ],
            expected_results=[
                ("3.00", "list_price", True),
                ("3.00", "list_price", False),
                ("1.73", "rate_sheet", True),
                ("1.73", "rate_sheet", False),
                ("2.00", "rate_sheet", True),
            ],
        ),
        CreditPriceLookupsTestCase(
            description="a refusal just before midnight is kept for its whole hour",
            lookups=[
                (890, role_account_row("ANALYST"), None, True),
                (910, role_account_row("ANALYST"), _GRANTED, False),
                (951, role_account_row("ANALYST"), _GRANTED, False),
            ],
            expected_results=[
                ("3.00", "list_price", True),
                ("3.00", "list_price", False),
                ("1.73", "rate_sheet", True),
            ],
        ),
        CreditPriceLookupsTestCase(
            description="a rate-sheet price read just before midnight is read again after it",
            lookups=[
                (890, role_account_row("ANALYST"), _GRANTED, False),
                (895, role_account_row("ANALYST"), (Decimal("9.99"), "USD"), False),
                (910, role_account_row("ANALYST"), (Decimal("2.00"), "USD"), False),
            ],
            expected_results=[
                ("1.73", "rate_sheet", True),
                ("1.73", "rate_sheet", False),
                ("2.00", "rate_sheet", True),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_lookups_by_account_and_role_when_pricing_then_each_reads_only_its_own_price(
    test_case: CreditPriceLookupsTestCase, tmp_path: Path
) -> None:
    seen: list[tuple[str, str, bool]] = []
    for minutes, account_row, rate_sheet_row, refused in test_case.lookups:
        account: FakeCostAccount = FakeCostAccount(
            account_row=account_row, rate_sheet_row=rate_sheet_row, rate_sheet_error=refused
        )
        price: CreditPrice = resolve_credit_price(
            connection=account, cache_dir=tmp_path, now=_DAY + timedelta(minutes=minutes)
        )
        seen.append((str(price.usd_per_credit), price.source, RATE_SHEET_SQL in account.statements))

    assert seen == test_case.expected_results


@pytest.mark.parametrize(
    "test_case",
    [
        ConfiguredPriceTestCase(
            description="a price set in the project is used without reading the account or rate sheet",
            usd_per_credit="1.50",
            rate_source="configured",
            expected_price="1.50",
            expected_source="configured",
            expected_price_reads=0,
        ),
        ConfiguredPriceTestCase(
            description="without one, the account and rate sheet are read",
            usd_per_credit="3.00",
            rate_source="default",
            expected_price="1.73",
            expected_source="rate_sheet",
            expected_price_reads=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_project_price_when_collecting_cost_then_no_price_lookup_or_cache(
    test_case: ConfiguredPriceTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    account: FakeCostAccount = FakeCostAccount(
        account_row=role_account_row("ORG_BILLING"), rate_sheet_row=_GRANTED, rate_sheet_error=False
    )
    monkeypatch.setattr(adapter, "connect", lambda _config: account)
    monkeypatch.setattr(
        "sqlbuild.adapters.snowflake.classes.snowflake_adapter.collect_snowflake_cost",
        FakeCostCollect(),
    )
    ledger: Path = tmp_path / "target" / "run" / "statements" / "statements.jsonl"

    summary: RunCostSummary = adapter.collect_run_cost(
        connection_config={},
        target_database="ANALYTICS",
        run_id="run-1",
        started_at=_DAY,
        completed_at=_DAY,
        statement_ledger_path=ledger,
        usd_per_credit=Decimal(test_case.usd_per_credit),
        rate_source=test_case.rate_source,
    )

    reads: int = sum(sql in (ACCOUNT_SQL, RATE_SHEET_SQL) for sql in account.statements)
    assert (str(summary.usd_per_credit), summary.rate_source, reads) == (
        test_case.expected_price,
        test_case.expected_source,
        test_case.expected_price_reads,
    )
    assert any(tmp_path.rglob("credit_price.json")) == bool(test_case.expected_price_reads)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
