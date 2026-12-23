from __future__ import annotations

from collections.abc import Callable
from typing import Any

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter


class InsertFaultDuckDbAdapter(DuckDbAdapter):
    """DuckDB adapter that fails when inserting into a configured snapshot target."""

    def __init__(self, *, fault_target: str) -> None:
        self.fault_target = fault_target

    def _execute(self, connection: Any, sql: str) -> Any:
        executor: Callable[..., Any] = {
            False: self._execute_sql,
            True: self._raise_insert_failure,
        }[sql.startswith(f"INSERT INTO {self.fault_target} ")]
        return executor(connection=connection, sql=sql)

    def _execute_sql(self, *, connection: Any, sql: str) -> Any:
        return super()._execute(connection=connection, sql=sql)

    def _raise_insert_failure(self, *, connection: Any, sql: str) -> Any:
        del connection, sql
        raise RuntimeError("injected snapshot insert failure")


def count_relation_rows(*, adapter: DuckDbAdapter, connection: Any, relation: str) -> int:
    """Return ``COUNT(*)`` for one relation through the adapter connection."""

    result: Any = adapter.execute(
        connection=connection, sql=f"SELECT COUNT(*) FROM {relation}"
    ).fetchone()
    return int(result[0])


CATALOG_VIEWS: int = 10_000
"""Views in the shared large catalog, named ``bulk_00000`` onwards in schema ``shop``."""

CATALOG_TABLES: int = 3_000
"""Empty tables in the shared large catalog, named ``stock_00000`` onwards in schema ``shop``."""
