"""Shared helpers for Postgres integration tests."""

from __future__ import annotations

import contextlib
import itertools
import re
import uuid
from pathlib import Path
from textwrap import dedent
from typing import Any

import psycopg

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter


def build_unique_schema_name(*, prefix: str) -> str:
    """Build a Postgres-safe unique schema name for test isolation."""

    suffix: str = uuid.uuid4().hex[:10]
    return f"{prefix}_{suffix}"


def qualified_name(*, schema: str, name: str) -> str:
    """Build a two-part unquoted Postgres relation name."""

    return f"{schema}.{name}"


def execute_statements(
    *, adapter: PostgresAdapter, connection: Any, statements: tuple[str, ...]
) -> None:
    for statement in statements:
        adapter.execute(connection=connection, sql=statement)


def fetch_rows(
    *, adapter: PostgresAdapter, connection: Any, sql: str
) -> tuple[tuple[object, ...], ...]:
    cursor: Any = adapter.execute(connection=connection, sql=sql)
    return tuple(tuple(row) for row in cursor.fetchall())


def write_seed_file(*, tmp_path: Path, filename: str, contents: str) -> Path:
    file_path: Path = tmp_path / filename
    file_path.write_text(contents, encoding="utf-8")
    return file_path


def build_statement_recorder() -> StatementRecorder:
    return StatementRecorder()


STATE_TABLE_RENDERER: re.Pattern[str] = re.compile(r"render_create_\w+_table_sql")
STATE_INDEX_RENDERER: re.Pattern[str] = re.compile(r"render_create_\w+_index_sqls")


def state_statements(adapter: PostgresAdapter, schema: str) -> tuple[tuple[str, ...], int]:
    """A first run's schema, state table and then state index DDL, and how many tables it makes."""

    names: list[str] = sorted(dir(adapter))
    tables: tuple[str, ...] = tuple(
        filter(
            None,
            (
                getattr(adapter, name)(database=None, schema=schema)
                for name in filter(lambda name: bool(STATE_TABLE_RENDERER.fullmatch(name)), names)
            ),
        )
    )
    indexes: tuple[str, ...] = tuple(
        filter(
            None,
            itertools.chain.from_iterable(
                getattr(adapter, name)(database=None, schema=schema)
                for name in filter(lambda name: bool(STATE_INDEX_RENDERER.fullmatch(name)), names)
            ),
        )
    )
    schemas: tuple[str, ...] = adapter.render_create_schema(database=None, schema=schema)
    return (*schemas, *tables, *indexes), len(tables)


def statements_wait(
    *, adapter: PostgresAdapter, connection: Any, statements: tuple[str, ...]
) -> bool:
    """Whether running `statements` reaches the connection's lock timeout."""

    with contextlib.suppress(psycopg.errors.LockNotAvailable):
        execute_statements(adapter=adapter, connection=connection, statements=statements)
        return False
    return True


SHOP_SOURCES: str = """load:
  name: shop
  kind: postgres
  connection: shop_db
  include: ["{schema}.*"]
  write_strategy: replace
sources:
  - name: shop__orders
    description: Orders
"""
SHOP_ORDER_NAMES: str = """MODEL (
  materialized table,
  description "Order names"
);

select id, name from __source("shop__orders")
"""
SHOP_CUSTOMER_NAMES: str = """MODEL (
  materialized table,
  description "Customer names"
);

select id, name from __source("shop__customers")
"""


def write_shop_project(*, root: Path, schema: str, postgres: dict[str, object]) -> Path:
    """A DuckDB project loading `schema`'s Postgres tables, with a model reading orders and one
    reading customers."""

    project_dir: Path = root / "project"
    (project_dir / "sql" / "sources").mkdir(parents=True)
    (project_dir / "sql" / "models").mkdir(parents=True)
    (project_dir / "sqlbuild_project.toml").write_text(
        dedent(
            f"""
            name = "shop_project"
            adapter = "duckdb"
            default_target = "dev"

            [connections.local]
            database = "shop.duckdb"

            [connections.shop_db]
            kind = "postgres"
            host = "{postgres["host"]}"
            port = {postgres["port"]}
            user = "{postgres["user"]}"
            dbname = "{postgres["dbname"]}"
            password = "${{ENV:SHOP_DB_PASSWORD}}"

            [targets.dev]
            connection = "local"
            schema = "dev"
            loader_schema = "raw"
            """
        ).lstrip()
    )
    (project_dir / "sql" / "sources" / "shop.yml").write_text(SHOP_SOURCES.format(schema=schema))
    (project_dir / "sql" / "models" / "order_names.sql").write_text(SHOP_ORDER_NAMES)
    (project_dir / "sql" / "models" / "customer_names.sql").write_text(SHOP_CUSTOMER_NAMES)
    return project_dir
