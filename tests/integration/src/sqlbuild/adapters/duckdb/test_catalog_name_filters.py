"""Catalog reads filtered by names stay fast in a schema of many relations."""

from __future__ import annotations

import time
from collections.abc import Iterator
from typing import Any

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.adapters.duckdb._test_types import (
    CatalogLookupTestCase,
    CatalogNameFilterTestCase,
)

_RELATIONS: int = 10_000
_PAGE: tuple[str, ...] = tuple(f"bulk_{index:05d}" for index in range(0, _RELATIONS, 5))
_TIME_LIMIT_SECONDS: float = 5.0
_TABLES: int = 3_000
_LOOKUPS: int = 100
_MAX_LOOKUP_TO_SCAN_RATIO: float = 2.0


@pytest.fixture(scope="module")
def catalog() -> Iterator[tuple[DuckDbAdapter, Any]]:
    adapter: DuckDbAdapter = DuckDbAdapter()
    connection: Any = adapter.connect({"database": ":memory:"})
    connection.execute("CREATE SCHEMA shop")
    connection.execute(
        ";".join(
            f"CREATE VIEW shop.bulk_{index:05d} AS SELECT {index} AS id"
            for index in range(_RELATIONS)
        )
    )
    connection.execute(
        ";".join(f"CREATE TABLE shop.stock_{index:05d} (id INTEGER)" for index in range(_TABLES))
    )
    yield adapter, connection
    adapter.close(connection)


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogNameFilterTestCase(
            description="relations",
            read=lambda adapter, connection, names: frozenset(
                relation.name
                for relation in adapter.list_relations(
                    connection=connection, database=None, schemas=("shop",), names=names
                )
            ),
        ),
        CatalogNameFilterTestCase(
            description="columns",
            read=lambda adapter, connection, names: frozenset(
                adapter.get_all_columns(
                    connection=connection, database=None, schemas=("shop",), names=names
                )
            ),
        ),
        CatalogNameFilterTestCase(
            description="view definitions",
            read=lambda adapter, connection, names: frozenset(
                adapter.read_view_definitions(
                    connection=connection, database=None, schema="shop", names=names
                )
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_page_of_names_in_a_large_schema_when_reading_the_catalog_then_it_is_fast(
    test_case: CatalogNameFilterTestCase, catalog: tuple[DuckDbAdapter, Any]
) -> None:
    adapter, connection = catalog
    started: float = time.perf_counter()

    found: frozenset[str] = test_case.read(adapter, connection, _PAGE)

    elapsed: float = time.perf_counter() - started
    assert found == frozenset(_PAGE)
    assert elapsed < _TIME_LIMIT_SECONDS, f"{test_case.description} took {elapsed:.1f} s"


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogLookupTestCase(
            description="relation exists",
            lookup=lambda adapter, connection, name: adapter.relation_exists(
                connection=connection, database=None, schema="shop", name=name
            ),
            scan_sql=(
                "SELECT count(*) FROM information_schema.tables "
                "WHERE table_schema = 'shop' AND table_catalog = current_database()"
            ),
            name_prefix="bulk",
            expected_value=True,
        ),
        CatalogLookupTestCase(
            description="row count estimate",
            lookup=lambda adapter, connection, name: (
                adapter.estimate_relation_row_count(
                    connection=connection, database=None, schema="shop", name=name
                ).row_count
            ),
            scan_sql=(
                "SELECT count(*) FROM duckdb_tables() "
                "WHERE database_name = current_database() AND schema_name = 'shop'"
            ),
            name_prefix="stock",
            expected_value=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_large_schema_when_looking_up_one_relation_then_it_costs_about_one_scan(
    test_case: CatalogLookupTestCase, catalog: tuple[DuckDbAdapter, Any]
) -> None:
    adapter, connection = catalog
    names: tuple[str, ...] = tuple(
        f"{test_case.name_prefix}_{index:05d}" for index in range(_LOOKUPS)
    )
    scan_started: float = time.perf_counter()
    scanned: list[object] = [connection.execute(test_case.scan_sql).fetchall() for _ in names]
    scan_seconds: float = time.perf_counter() - scan_started

    lookup_started: float = time.perf_counter()
    found: list[object] = [test_case.lookup(adapter, connection, name) for name in names]
    lookup_seconds: float = time.perf_counter() - lookup_started

    ratio: float = lookup_seconds / scan_seconds
    assert len(scanned) == _LOOKUPS
    assert found == [test_case.expected_value] * _LOOKUPS
    assert ratio < _MAX_LOOKUP_TO_SCAN_RATIO, (
        f"{test_case.description}: {lookup_seconds:.2f} s of lookups, {scan_seconds:.2f} s of scans"
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
