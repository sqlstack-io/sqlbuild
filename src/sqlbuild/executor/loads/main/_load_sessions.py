"""The session a load's SQLLoad target writes through, on the build's warehouse connection."""

from __future__ import annotations

import json
from contextvars import Context, copy_context
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.main.open_load_session import open_load_session
from sqlbuild.executor.loads.constants import LOAD_METHOD_KEY


def load_sessions(
    *,
    session: str,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    base_connection: Any,
    database: str | None,
    in_place: bool,
    table: str | None = None,
) -> dict[str, dict[str, object]]:
    """`session` as `run_sqlload_project` takes it; files read in place only when `in_place`."""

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
            "load_method": _load_method(connection_config) if in_place else None,
        }
    }


def _load_method(connection_config: dict[str, object]) -> str | None:
    """The connection's SQLLoad `load_method` as JSON, or `None` when it has none."""

    load_method: object = connection_config.get(LOAD_METHOD_KEY)
    return None if load_method is None else json.dumps(load_method)
