"""Rebuild tables through real adapters and the run's metadata cache over a scripted catalog.

Every statement an adapter sends is recorded and classified, so the catalog queries one build
sends can be counted without a warehouse; the run's cache observes every statement, DDL included.
"""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Callable
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.relations.classes.relation_metadata_cache import RelationMetadataCache
from sqlbuild.adapter.relations.main.cached_relation_columns import cached_relation_columns
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.relation_metadata_cache_scope import (
    relation_metadata_cache_scope,
)
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter

DATABASE: str = "analytics"
SCHEMA: str = "marts"
_OTHER: str = "other"
_COLUMNS: tuple[tuple[str, str, None, None, None], ...] = (
    ("order_id", "bigint", None, None, None),
    ("amount", "decimal(10,2)", None, None, None),
)
_KINDS: tuple[tuple[re.Pattern[str], str], ...] = (
    (re.compile(r"information_schema\.tables WHERE 1=1", re.I), "listing"),
    (re.compile(r"^SELECT 1 FROM \S*information_schema\.tables", re.I), "existence"),
    (re.compile(r"information_schema\.columns|^DESCRIBE TABLE", re.I), "relation columns"),
    (re.compile(r""), _OTHER),
)
_RELATION_NAME: re.Pattern[str] = re.compile(
    r"table_name = '([^']*)'|`([^`]*)`$|'(?:[^'.]*\.)?([^'.]*)'::regclass", re.I
)
_STRICT_COLUMN_READ: re.Pattern[str] = re.compile(r"::regclass|^DESCRIBE TABLE")
ADAPTERS: dict[str, Callable[[], BaseAdapter]] = {
    "postgres": PostgresAdapter,
    "sqlserver": SqlServerAdapter,
    "databricks": DatabricksAdapter,
}


def catalog_kind(sql: str) -> str:
    """The kind of catalog read one statement is, or ``other`` for any other statement."""

    return next(filter(lambda pair: pair[0].search(sql), _KINDS))[1]


def _relation_name(sql: str) -> str:
    return "".join(next(iter(_RELATION_NAME.findall(sql)), ("", "", "")))


def _raise_missing(name: str) -> list[tuple[Any, ...]]:
    raise LookupError(f"relation {name} does not exist")


_COLUMN_ANSWERS: dict[tuple[bool, bool], Callable[[str], list[tuple[Any, ...]]]] = {
    (True, False): lambda _name: list(_COLUMNS),
    (True, True): lambda _name: list(_COLUMNS),
    (False, False): lambda _name: [],
    (False, True): _raise_missing,
}


class ScriptedCatalogCursor:
    """A cursor answering catalog reads from the scripted catalog it was opened on."""

    def __init__(self, catalog: ScriptedCatalog) -> None:
        self.catalog: ScriptedCatalog = catalog
        self.rows: list[tuple[Any, ...]] = []

    def execute(self, sql: str) -> ScriptedCatalogCursor:
        self.rows = self.catalog.answer(sql)
        return self

    def fetchall(self) -> list[tuple[Any, ...]]:
        return list(self.rows)

    def fetchone(self) -> tuple[Any, ...] | None:
        return next(iter(self.rows), None)

    def close(self) -> None:
        self.rows = []


class ScriptedCatalog:
    """One schema's tables, which every catalog read answers from; also the connection."""

    def __init__(self, *, tables: tuple[str, ...]) -> None:
        self.tables: frozenset[str] = frozenset(tables)
        self.statements: list[str] = []
        self.observers: list[Callable[[str], None]] = []

    def execute(self, sql: str) -> ScriptedCatalogCursor:
        return ScriptedCatalogCursor(self).execute(sql)

    def cursor(self) -> ScriptedCatalogCursor:
        return ScriptedCatalogCursor(self)

    def answer(self, sql: str) -> list[tuple[Any, ...]]:
        """Record ``sql``, tell the observers it ran and return the rows it reads."""

        self.statements.append(sql)
        name: str = _relation_name(sql)
        answers: dict[str, Callable[[], list[tuple[Any, ...]]]] = {
            "listing": lambda: [(table, SCHEMA, "BASE TABLE", None, None) for table in self.tables],
            "existence": lambda: [(1,)] * (name in self.tables),
            "relation columns": lambda: _COLUMN_ANSWERS[
                (name in self.tables, _STRICT_COLUMN_READ.search(sql) is not None)
            ](name),
            _OTHER: list,
        }
        rows: list[tuple[Any, ...]] = answers[catalog_kind(sql)]()
        for observe in self.observers:
            observe(sql)
        return rows

    def catalog_reads(self) -> dict[str, int]:
        """Catalog statements sent so far, by kind."""

        counts: Counter[str] = Counter(map(catalog_kind, self.statements))
        del counts[_OTHER]
        return dict(sorted(counts.items()))


def chain_catalog(*, models: int) -> ScriptedCatalog:
    """A catalog holding ``models`` built tables and the staging table each rebuild creates."""

    names: tuple[str, ...] = tuple(f"orders_{index}" for index in range(models))
    return ScriptedCatalog(tables=(*names, *(f"{name}__staging" for name in names)))


def rebuild_tables(*, adapter: BaseAdapter, catalog: ScriptedCatalog, models: int) -> None:
    """Rebuild ``models`` existing tables the way a staged build does, under one metadata cache."""

    cache: RelationMetadataCache
    with relation_metadata_cache_scope(adapter=adapter) as cache:
        catalog.observers.append(lambda sql: cache.observe_statement(sql=sql))
        for index in range(models):
            _rebuild_one(adapter=adapter, catalog=catalog, name=f"orders_{index}")


def _rebuild_one(*, adapter: BaseAdapter, catalog: ScriptedCatalog, name: str) -> None:
    staging: str = f"{name}__staging"
    target_qualified: str = f"{DATABASE}.{SCHEMA}.{name}"
    staging_qualified: str = f"{DATABASE}.{SCHEMA}.{staging}"
    retired_qualified: str = f"{DATABASE}.{SCHEMA}.{name}__retired"
    _ = catalog.execute(f"CREATE TABLE {staging_qualified} AS SELECT 1 AS order_id")
    _ = cached_relation_columns(
        adapter=adapter, connection=catalog, database=DATABASE, schema=SCHEMA, name=staging
    )
    _ = cached_relation_exists(
        adapter=adapter, connection=catalog, database=DATABASE, schema=SCHEMA, name=name
    )
    statements: tuple[str, ...] = (
        *adapter.render_rename(origin=target_qualified, destination=retired_qualified),
        *adapter.render_rename(origin=staging_qualified, destination=target_qualified),
        f"DROP TABLE IF EXISTS {retired_qualified}",
    )
    for statement in statements:
        _ = catalog.execute(statement)
