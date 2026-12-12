"""Open the session SQLLoad loads one table on."""

from __future__ import annotations

import tempfile
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.observed_connection import ObservedConnection
from sqlbuild.adapters.databricks.constants import STAGING_LOCAL_PATH_KEY
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.constants import (
    DATABRICKS_ADAPTER,
    DUCKDB_BACKED_ADAPTERS,
    SNOWFLAKE_ADAPTER,
)


def open_load_session(
    *,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    base_connection: Any,
    table: str | None = None,
) -> LoadSession:
    """An autocommit session of its own whose refusals name `table`; on DuckDB, a cursor."""
    if adapter.adapter_name in DUCKDB_BACKED_ADAPTERS:
        raw_base: Any = getattr(base_connection, "raw_connection", base_connection)
        connection: Any = ObservedConnection(
            raw_connection=raw_base.cursor(), adapter=adapter.adapter_name
        )
        return LoadSession(adapter=adapter, connection=connection)
    config: dict[str, object] = dict(connection_config)
    if adapter.adapter_name == DATABRICKS_ADAPTER:
        config[STAGING_LOCAL_PATH_KEY] = tempfile.gettempdir()
    connection = adapter.connect(config)
    if adapter.adapter_name == SNOWFLAKE_ADAPTER:
        getattr(connection, "raw_connection", connection).autocommit(True)
    return LoadSession(
        adapter=adapter,
        connection=connection,
        connection_config=connection_config,
        table=table,
    )
