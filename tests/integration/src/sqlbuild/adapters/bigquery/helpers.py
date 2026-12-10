"""Shared helpers for BigQuery integration tests."""

from __future__ import annotations

import os
import re
import time
import uuid
from collections.abc import Callable
from datetime import datetime
from operator import itemgetter
from pathlib import Path
from types import MappingProxyType
from typing import Any

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import (
    DeclaredTableKeys,
    ForeignKeyConstraint,
    TableFreshnessMetadata,
)
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter

_ENV_KEYS: tuple[str, ...] = ("SQB_TEST_BIGQUERY_PROJECT",)
_DEFAULT_LOCATION: str = "europe-west2"


def _missing_env_key(key: str) -> tuple[str, ...]:
    return (key,)


def _present_env_key(key: str) -> tuple[str, ...]:
    del key
    return ()


def _skip_missing_env(missing: tuple[str, ...]) -> None:
    pytest.skip("BigQuery credentials not configured: " + ", ".join(sorted(missing)))


def _accept_env(missing: tuple[str, ...]) -> None:
    del missing


_ENV_KEY_RESULTS: MappingProxyType[bool, Callable[[str], tuple[str, ...]]] = MappingProxyType(
    {False: _missing_env_key, True: _present_env_key}
)
_ENV_VALIDATORS: MappingProxyType[bool, Callable[[tuple[str, ...]], None]] = MappingProxyType(
    {False: _accept_env, True: _skip_missing_env}
)


def build_bigquery_connection_config(*, schema: str | None = None) -> dict[str, object]:
    """Return BigQuery connection config from required env vars or skip."""

    missing: tuple[str, ...] = sum(
        (_ENV_KEY_RESULTS[bool(os.environ.get(key))](key) for key in _ENV_KEYS),
        (),
    )
    _ENV_VALIDATORS[bool(missing)](missing)
    return {
        "project": os.environ["SQB_TEST_BIGQUERY_PROJECT"],
        "location": os.environ.get("SQB_TEST_BIGQUERY_LOCATION", _DEFAULT_LOCATION),
        "schema": schema,
    }


def build_unique_dataset_name(*, prefix: str) -> str:
    """Build a BigQuery-safe unique dataset name."""

    normalized_prefix: str = re.sub(r"[^A-Za-z0-9_]", "_", prefix).lower().strip("_")
    suffix: str = uuid.uuid4().hex[:10].lower()
    return f"{normalized_prefix}_{suffix}"


def qualified_name(*, project: str, dataset: str, name: str) -> str:
    """Build a fully qualified BigQuery relation name."""

    return f"`{project}.{dataset}.{name}`"


def execute_statements(
    *,
    adapter: BigQueryAdapter,
    connection: Any,
    statements: tuple[str, ...],
) -> None:
    """Execute a sequence of SQL statements against BigQuery."""

    statement: str
    for statement in statements:
        adapter.execute(connection=connection, sql=statement)


def fetch_rows(
    *, adapter: BigQueryAdapter, connection: Any, sql: str
) -> tuple[tuple[object, ...], ...]:
    """Fetch all rows for a query."""

    cursor: Any = adapter.execute(connection=connection, sql=sql)
    try:
        return tuple(tuple(row) for row in cursor.fetchall())
    finally:
        cursor.close()


def write_seed_file(*, tmp_path: Path, filename: str, contents: str) -> Path:
    """Write a seed CSV file for BigQuery adapter tests."""

    file_path: Path = tmp_path / filename
    file_path.write_text(contents, encoding="utf-8")
    return file_path


def build_statement_recorder() -> StatementRecorder:
    """Build a statement recorder for adapter mutation operations."""

    return StatementRecorder()


def wait_for_bigquery_freshness_after(
    *,
    adapter: BigQueryAdapter,
    connection: Any,
    database: str,
    schema: str,
    name: str,
    previous_data_version: datetime,
) -> TableFreshnessMetadata:
    """Poll BigQuery table metadata until modified time advances."""

    metadata: TableFreshnessMetadata = adapter.get_table_freshness_metadata(
        connection=connection,
        database=database,
        schema=schema,
        name=name,
    )
    try:
        for _ in range(12):
            data_version: object = metadata.data_version
            advanced: bool = (
                isinstance(data_version, datetime) and data_version > previous_data_version
            )
            _FRESHNESS_ACTIONS[advanced](metadata)
            time.sleep(5)
            metadata = adapter.get_table_freshness_metadata(
                connection=connection,
                database=database,
                schema=schema,
                name=name,
            )
    except _FreshnessAdvanced as advanced_result:
        return advanced_result.metadata
    return metadata


class _FreshnessAdvanced(Exception):
    def __init__(self, metadata: TableFreshnessMetadata) -> None:
        self.metadata = metadata


def _return_advanced_freshness(metadata: TableFreshnessMetadata) -> None:
    raise _FreshnessAdvanced(metadata)


def _continue_freshness_poll(metadata: TableFreshnessMetadata) -> None:
    del metadata


_FRESHNESS_ACTIONS: MappingProxyType[bool, Callable[[TableFreshnessMetadata], None]] = (
    MappingProxyType({False: _continue_freshness_poll, True: _return_advanced_freshness})
)


def bigquery_table_keys(
    *, connection: Any, table_id: str
) -> tuple[tuple[str, ...], tuple[tuple[tuple[str, ...], str, tuple[str, ...]], ...]]:
    """The table's primary key columns and its foreign keys as `(columns, target table, fields)`."""

    constraints: dict[str, Any] = (
        connection.client.get_table(table_id).to_api_repr().get("tableConstraints", {})
    )
    return (
        tuple(constraints.get("primaryKey", {}).get("columns", ())),
        tuple(sorted(map(_foreign_key_shape, constraints.get("foreignKeys", ())))),
    )


def _foreign_key_shape(
    key: dict[str, Any],
) -> tuple[tuple[str, ...], str, tuple[str, ...]]:
    references: list[dict[str, str]] = key["columnReferences"]
    return (
        tuple(map(itemgetter("referencingColumn"), references)),
        key["referencedTable"]["tableId"],
        tuple(map(itemgetter("referencedColumn"), references)),
    )


def create_keyed_orders(
    *, adapter: BigQueryAdapter, connection: Any, project: str, dataset: str
) -> tuple[tuple[str, ...], int]:
    """Create keyed customers and orders tables; the refusals and the statements keying orders.

    Orders gets a primary key on `order_id` and a foreign key from `customer_id` to customers.
    """

    customers: str = qualified_name(project=project, dataset=dataset, name="customers")
    orders: str = qualified_name(project=project, dataset=dataset, name="orders")
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            f"CREATE TABLE {customers} AS SELECT 7 AS customer_id",
            f"CREATE TABLE {orders} AS SELECT 1 AS order_id, 7 AS customer_id",
        ),
    )
    orders_recorder: StatementRecorder = build_statement_recorder()
    refusals: tuple[str, ...] = adapter.apply_declared_keys(
        connection=connection,
        destination=customers,
        keys=DeclaredTableKeys(primary=("customer_id",), foreign=(), rely=False),
        statement_recorder=build_statement_recorder(),
    ) + adapter.apply_declared_keys(
        connection=connection,
        destination=orders,
        keys=DeclaredTableKeys(
            primary=("order_id",),
            foreign=(
                ForeignKeyConstraint(
                    columns=("customer_id",), relation=customers, fields=("customer_id",)
                ),
            ),
            rely=False,
        ),
        statement_recorder=orders_recorder,
    )
    return refusals, len(orders_recorder.snapshot())
