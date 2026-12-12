"""Shared helpers for Postgres integration tests."""

from __future__ import annotations

import contextlib
import itertools
import re
import uuid
from pathlib import Path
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
