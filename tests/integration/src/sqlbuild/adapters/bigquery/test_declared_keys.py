"""Real BigQuery: declared keys go out in one statement and never block a table or column rename."""

from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from tests.integration.src.sqlbuild.adapters.bigquery._test_types import (
    BigQueryKeyedColumnRenameTestCase,
    BigQueryKeyedTableRenameTestCase,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    bigquery_table_keys,
    build_statement_recorder,
    create_keyed_orders,
    qualified_name,
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryKeyedTableRenameTestCase(
            description="a renamed table loses only its primary key",
            new_name="orders_renamed",
            expected_keys=((), ((("customer_id",), "customers", ("customer_id",)),)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_keyed_table_when_renaming_it_then_bigquery_drops_only_its_primary_key(
    test_case: BigQueryKeyedTableRenameTestCase,
    adapter: BigQueryAdapter,
    connection: Any,
    bigquery_project: str,
    bigquery_dataset: str,
) -> None:
    keyed: tuple[tuple[str, ...], int] = create_keyed_orders(
        adapter=adapter, connection=connection, project=bigquery_project, dataset=bigquery_dataset
    )

    adapter.rename(
        connection=connection,
        origin=qualified_name(project=bigquery_project, dataset=bigquery_dataset, name="orders"),
        destination=qualified_name(
            project=bigquery_project, dataset=bigquery_dataset, name=test_case.new_name
        ),
        statement_recorder=build_statement_recorder(),
    )

    # No refusals, and the primary and foreign key of orders went out as one ALTER TABLE.
    assert keyed == ((), 1)
    assert (
        bigquery_table_keys(
            connection=connection,
            table_id=f"{bigquery_project}.{bigquery_dataset}.{test_case.new_name}",
        )
        == test_case.expected_keys
    )


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryKeyedColumnRenameTestCase(
            description="renaming a foreign key column drops only that foreign key",
            old_name="customer_id",
            new_name="client_id",
            expected_keys=(("order_id",), ()),
        ),
        BigQueryKeyedColumnRenameTestCase(
            description="renaming a primary key column drops only the primary key",
            old_name="order_id",
            new_name="id",
            expected_keys=((), ((("customer_id",), "customers", ("customer_id",)),)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_keyed_table_when_renaming_a_key_column_then_bigquery_drops_only_its_keys(
    test_case: BigQueryKeyedColumnRenameTestCase,
    adapter: BigQueryAdapter,
    connection: Any,
    bigquery_project: str,
    bigquery_dataset: str,
) -> None:
    keyed: tuple[tuple[str, ...], int] = create_keyed_orders(
        adapter=adapter, connection=connection, project=bigquery_project, dataset=bigquery_dataset
    )

    adapter.rename_column(
        connection=connection,
        destination=qualified_name(
            project=bigquery_project, dataset=bigquery_dataset, name="orders"
        ),
        old_name=test_case.old_name,
        new_name=test_case.new_name,
        statement_recorder=build_statement_recorder(),
    )

    assert keyed == ((), 1)
    assert (
        bigquery_table_keys(
            connection=connection, table_id=f"{bigquery_project}.{bigquery_dataset}.orders"
        )
        == test_case.expected_keys
    )
