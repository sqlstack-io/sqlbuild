from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.adapters.helpers import warehouse_unavailable
from tests.integration.src.sqlbuild.adapters.postgres.helpers import build_unique_schema_name


def pytest_collection_modifyitems(items: list[pytest.Item]) -> None:
    test_dir: Path = Path(__file__).resolve().parent
    for item in items:
        if not Path(str(item.path)).resolve().is_relative_to(test_dir):
            continue
        item.add_marker(pytest.mark.real_warehouse)
        item.add_marker(pytest.mark.postgres)


@pytest.fixture(scope="session")
def postgres_container() -> Iterator[Any]:
    from testcontainers.postgres import PostgresContainer

    try:
        container: PostgresContainer = PostgresContainer("postgres:17")
        container.start()
    except Exception as exc:
        warehouse_unavailable(f"Docker not available for Postgres testcontainer: {exc}")
    try:
        yield container
    finally:
        container.stop()


@pytest.fixture(scope="session")
def postgres_container_config(postgres_container: Any) -> dict[str, object]:
    return {
        "host": postgres_container.get_container_host_ip(),
        "port": int(postgres_container.get_exposed_port(5432)),
        "dbname": postgres_container.dbname,
        "user": postgres_container.username,
        "password": postgres_container.password,
    }


@pytest.fixture
def adapter() -> PostgresAdapter:
    return PostgresAdapter()


@pytest.fixture
def postgres_schema() -> str:
    return build_unique_schema_name(prefix="sqb_integration")


@pytest.fixture
def connection(
    adapter: PostgresAdapter,
    postgres_container_config: dict[str, object],
    postgres_schema: str,
) -> Iterator[Any]:
    conn: Any = adapter.connect(postgres_container_config)
    adapter.execute(connection=conn, sql=f"CREATE SCHEMA IF NOT EXISTS {postgres_schema}")
    try:
        yield conn
    finally:
        adapter.execute(connection=conn, sql=f"DROP SCHEMA IF EXISTS {postgres_schema} CASCADE")
        adapter.close(conn)
