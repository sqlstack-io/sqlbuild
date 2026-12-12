"""The session a load's SQLLoad target writes through, on the build's warehouse connection."""

from __future__ import annotations

import json
from contextvars import Context, copy_context
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.constants import SESSION_CALLS, SQLLOAD_OPTION_KEYS
from sqlbuild.executor.load_sessions.main.open_load_session import open_load_session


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
            "supports": list(SESSION_CALLS.get(adapter.adapter_name, ())),
            "options": json.dumps(
                _options(adapter=adapter.adapter_name, connection_config=connection_config)
                if in_place
                else {}
            ),
        }
    }


def _options(*, adapter: str, connection_config: dict[str, object]) -> dict[str, object]:
    """The connection's keys SQLLoad reads through `adapter`'s session, those it sets."""

    return {
        key: connection_config[key]
        for key in SQLLOAD_OPTION_KEYS.get(adapter, ())
        if connection_config.get(key) is not None
    }
