"""The config a load opens its warehouse sessions with."""

from __future__ import annotations

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.constants import DUCKDB_BACKED_ADAPTERS
from sqlbuild.executor.load_sessions.exceptions import LoadSessionError
from sqlbuild.executor.scheduling.classes.session_warehouses import split_configured_warehouse


def load_config(
    *,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    loader_connection_config: dict[str, object] | None,
) -> dict[str, object]:
    """The target's `loader_connection` config, else the build's `connection_config`."""

    if loader_connection_config is None:
        return connection_config
    if adapter.adapter_name in DUCKDB_BACKED_ADAPTERS:
        raise LoadSessionError(
            f"loader_connection is not supported on {adapter.adapter_name}: a "
            f"{adapter.adapter_name} build loads through its own database connection. "
            "Remove loader_connection from the target."
        )
    return split_configured_warehouse(loader_connection_config)[0]
