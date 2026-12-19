"""The session a load's SQLLoad target writes through, on the build's warehouse connection."""

from __future__ import annotations

import json
from contextvars import Context, copy_context
from typing import Any

from sqlbuild._native import sqlload_session_calls, sqlload_session_option_keys
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.constants import (
    DATABRICKS_ADAPTER,
    DATABRICKS_VOLUME_KEY,
)
from sqlbuild.executor.load_sessions.exceptions import LoadSessionError
from sqlbuild.executor.load_sessions.main.open_load_session import open_load_session


def load_sessions(
    *,
    session: str,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    base_connection: Any,
    database: str | None,
    loads: str,
    table: str | None = None,
    stages: bool = True,
) -> dict[str, dict[str, object]]:
    """`session` for `run_sqlload_project` with `loads`' keys; Databricks staging needs a volume."""

    if (
        stages
        and adapter.adapter_name == DATABRICKS_ADAPTER
        and not connection_config.get(DATABRICKS_VOLUME_KEY)
    ):
        raise LoadSessionError(
            "Databricks loads stage their files in a Unity Catalog volume, and this connection "
            f"names none. Set `{DATABRICKS_VOLUME_KEY}` on the Databricks connection, such as "
            f'{DATABRICKS_VOLUME_KEY} = "my_catalog.raw.sqlbuild_stage".'
        )
    context: Context = copy_context()

    def opener() -> LoadSession:
        """Open in the build's context: SQLLoad calls from threads that start without one."""

        return context.copy().run(
            open_load_session,
            adapter=adapter,
            connection_config=connection_config,
            base_connection=base_connection,
            table=table,
        )

    return {
        session: {
            "adapter": adapter.adapter_name,
            "database": database,
            "opener": opener,
            "description": f"the project's {adapter.adapter_name} warehouse",
            "supports": sqlload_session_calls(adapter=adapter.adapter_name),
            "options": json.dumps(
                _options(
                    keys=sqlload_session_option_keys(adapter=adapter.adapter_name, loads=loads),
                    connection_config=connection_config,
                )
            ),
        }
    }


def _options(*, keys: list[str], connection_config: dict[str, object]) -> dict[str, object]:
    """The connection's `keys` SQLLoad reads through the session, those it sets."""

    return {key: connection_config[key] for key in keys if connection_config.get(key) is not None}
