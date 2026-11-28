from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapters.sqlite.classes.sqlite_adapter import SqliteAdapter
from tests.integration.src.sqlbuild.adapters.sqlite._test_types import (
    SqliteReturningSnapshotKeyTestCase,
)
from tests.integration.src.sqlbuild.adapters.sqlite.helpers import (
    apply_customer_plan_changes,
    fetch_rows,
    load_customers,
    run_sql,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqliteReturningSnapshotKeyTestCase(
            description="a key deleted and returning the same day opens after its close",
            expected_versions=(("basic", None, 1, 0), ("pro", 1, 0, 1)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_iso_text_updated_at_when_a_deleted_key_returns_the_same_day_then_it_opens_after_its_close(
    test_case: SqliteReturningSnapshotKeyTestCase, adapter: SqliteAdapter, connection: Any
) -> None:
    today: str = str(
        fetch_rows(
            adapter=adapter, connection=connection, sql="SELECT strftime('%Y-%m-%d', 'now')"
        )[0][0]
    )
    load_customers(
        adapter=adapter,
        connection=connection,
        rows="(1, 'basic', '2026-01-01T10:00:00'), (2, 'basic', '2026-01-01T10:00:00')",
    )
    run_sql(
        adapter=adapter,
        connection=connection,
        statements=adapter.render_create_initial_snapshot_destination(
            table_type="table",
            destination="customer_plans",
            origin="customers",
            snapshot_strategy="timestamp",
            updated_at_column="updated_at",
            observed_at_column=None,
            valid_from_column="valid_from",
            valid_to_column="valid_to",
            initial_valid_from=None,
        ),
    )
    load_customers(
        adapter=adapter, connection=connection, rows="(1, 'basic', '2026-01-01T10:00:00')"
    )
    apply_customer_plan_changes(adapter=adapter, connection=connection)
    load_customers(
        adapter=adapter,
        connection=connection,
        rows=f"(1, 'basic', '2026-01-01T10:00:00'), (2, 'pro', '{today}T00:00:01')",
    )
    apply_customer_plan_changes(adapter=adapter, connection=connection)

    versions: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=(
            "SELECT plan, julianday(valid_from) >= julianday(LAG(valid_to) OVER "
            "(ORDER BY valid_from)), valid_from = updated_at, valid_to IS NULL "
            "FROM customer_plans WHERE customer_id = 2 ORDER BY valid_from"
        ),
    )
    assert versions == test_case.expected_versions, test_case.description
