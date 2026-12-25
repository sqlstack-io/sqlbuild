from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.adapters.helpers import warehouse_unavailable


def pytest_collection_modifyitems(items: list[pytest.Item]) -> None:
    test_dir: Path = Path(__file__).resolve().parent
    for item in items:
        if not Path(str(item.path)).resolve().is_relative_to(test_dir):
            continue
        item.add_marker(pytest.mark.real_warehouse)
        item.add_marker(pytest.mark.postgres)


@pytest.fixture(scope="session")
def postgres_e2e_container() -> Any:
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
def postgres_e2e_config(postgres_e2e_container: Any) -> dict[str, object]:
    return {
        "host": postgres_e2e_container.get_container_host_ip(),
        "port": int(postgres_e2e_container.get_exposed_port(5432)),
        "dbname": postgres_e2e_container.dbname,
        "user": postgres_e2e_container.username,
        "password": postgres_e2e_container.password,
    }


@pytest.fixture
def role_login(postgres_e2e_config: dict[str, object]) -> Any:
    """The `role_login` login's connection, a member of the role `Transformer`, which owns a
    fresh schema; yields the schema and the connection."""

    from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
        cleanup_postgres_schema,
        execute_postgres_sql,
        role_schema,
    )

    schema: str = role_schema(login="role_login", role="Transformer", config=postgres_e2e_config)
    yield schema, {**postgres_e2e_config, "user": "role_login", "password": "role_login"}
    execute_postgres_sql(sql="ALTER ROLE role_login RESET role", config=postgres_e2e_config)
    cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)


@pytest.fixture
def sink_schema(postgres_e2e_config: dict[str, object]) -> Iterator[str]:
    """A schema name for the sink to load into, dropped afterwards."""

    from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
        build_unique_schema_name,
        cleanup_postgres_schema,
    )

    schema: str = build_unique_schema_name(prefix="sink")
    yield schema
    cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
