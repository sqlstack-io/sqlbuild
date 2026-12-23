"""Catalog reads filtered by a page of names stay fast in a schema of many relations."""

from __future__ import annotations

import time
from collections.abc import Iterator
from typing import Any

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.adapters.duckdb._test_types import CatalogNameFilterTestCase

_RELATIONS: int = 10_000
_PAGE: tuple[str, ...] = tuple(f"bulk_{index:05d}" for index in range(0, _RELATIONS, 5))
_TIME_LIMIT_SECONDS: float = 5.0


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


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
