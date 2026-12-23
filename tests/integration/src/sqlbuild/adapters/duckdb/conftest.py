from __future__ import annotations

from collections.abc import Iterator
from typing import Any

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.adapters.duckdb.helpers import CATALOG_TABLES, CATALOG_VIEWS


@pytest.fixture
def adapter() -> DuckDbAdapter:
    return DuckDbAdapter()


@pytest.fixture
def connection(adapter: DuckDbAdapter) -> Iterator[Any]:
    conn: Any = adapter.connect({"database": ":memory:"})
    yield conn
    adapter.close(conn)


@pytest.fixture(scope="module")
def large_catalog() -> Iterator[tuple[DuckDbAdapter, Any]]:
    """An in-memory catalog of many views and tables in one schema, read but never changed."""

    adapter: DuckDbAdapter = DuckDbAdapter()
    conn: Any = adapter.connect({"database": ":memory:"})
    conn.execute("CREATE SCHEMA shop")
    conn.execute(
        ";".join(
            f"CREATE VIEW shop.bulk_{index:05d} AS SELECT {index} AS id"
            for index in range(CATALOG_VIEWS)
        )
    )
    conn.execute(
        ";".join(
            f"CREATE TABLE shop.stock_{index:05d} (id INTEGER)" for index in range(CATALOG_TABLES)
        )
    )
    yield adapter, conn
    adapter.close(conn)
