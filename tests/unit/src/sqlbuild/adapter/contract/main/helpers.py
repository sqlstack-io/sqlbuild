"""Driver-shaped error doubles and recording connections for relation probe and race tests."""

from __future__ import annotations

from collections.abc import Callable
from functools import partial
from types import SimpleNamespace
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter

ADAPTERS_BY_NAME: dict[str, type[BaseAdapter]] = {
    "bigquery": BigQueryAdapter,
    "databricks": DatabricksAdapter,
    "duckdb": DuckDbAdapter,
    "postgres": PostgresAdapter,
    "snowflake": SnowflakeAdapter,
    "sqlserver": SqlServerAdapter,
}


PROBE_SQL_PREFIX: str = "SELECT 1 FROM "


class BinderException(Exception):
    """DuckDB binder error shape."""


class ProgrammingError(Exception):
    """Snowflake connector error shape carrying an errno."""

    def __init__(self, message: str, *, errno: int) -> None:
        super().__init__(message)
        self.errno: int = errno


class UndefinedTable(Exception):
    """Psycopg error shape carrying a SQLSTATE."""

    def __init__(self, message: str, *, sqlstate: str) -> None:
        super().__init__(message)
        self.sqlstate: str = sqlstate


class NotFound(Exception):
    """Google API not-found error shape."""

    code: int = 404


class Forbidden(Exception):
    """Google API permission error shape."""

    code: int = 403


class CatalogException(Exception):
    """DuckDB catalog error shape."""


class ProbeRows:
    """Cursor double returning fixed rows."""

    def __init__(self, rows: list[tuple[object, ...]]) -> None:
        self.rows: list[tuple[object, ...]] = rows

    def fetchall(self) -> list[tuple[object, ...]]:
        return self.rows


class RecordingProbeConnection:
    """Connection double: probes raise configured driver errors; other reads return rows."""

    def __init__(
        self,
        *,
        errors: tuple[Exception, ...] = (),
        role: str | None = None,
    ) -> None:
        self.errors_by_probe: dict[bool, tuple[Exception, ...]] = {True: errors, False: ()}
        self.raw_connection: SimpleNamespace = SimpleNamespace(role=role)
        self.statements: list[str] = []

    def execute(self, sql: str, *args: Any, **kwargs: Any) -> ProbeRows:
        del args, kwargs
        self.statements.append(sql)
        error: Exception
        for error in self.errors_by_probe[sql.startswith(PROBE_SQL_PREFIX)]:
            raise error
        return ProbeRows([])

    def reopenable(self, sql: str) -> bool:
        """A connection with no login to reopen, so an expired login reaches the probe."""

        del sql
        return False


def _fail(message: str) -> None:
    raise RuntimeError(message)


def _succeed() -> None:
    return None


class RaceLosingConnection:
    """A driver connection whose first statements fail with `errors`, then succeed."""

    def __init__(self, errors: tuple[str, ...]) -> None:
        self.outcomes: list[Callable[[], None]] = [*map(partial(partial, _fail), errors), _succeed]
        self.executed_sql: list[str] = []

    def execute(self, sql: str) -> None:
        self.executed_sql.append(sql)
        self.outcomes.pop(0)()


def sql_server_schema(adapter: BaseAdapter) -> str:
    return adapter.render_create_schema(database=None, schema="orders_state")[0]


def sql_server_index(adapter: BaseAdapter) -> str:
    return adapter.render_create_node_result_index_sqls(database=None, schema="orders_state")[0]


def databricks_state_table(adapter: BaseAdapter) -> str:
    return adapter.render_create_microbatch_state_table_sql(database=None, schema="orders_state")


def orders_insert(adapter: BaseAdapter) -> str:
    del adapter
    return "INSERT INTO orders_state.orders VALUES (1)"


def sql_server_create_then_insert(adapter: BaseAdapter) -> str:
    return f"{sql_server_schema(adapter)}; INSERT INTO orders_state.orders VALUES (1)"
