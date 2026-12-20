"""The destinations a plan's sinks write, and the adapter checking a sink connection's catalog."""

from __future__ import annotations

from collections.abc import Mapping

from sqlbuild._native import PlanOutput
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import LoadDestination
from sqlbuild.adapter.discovery.main.resolve_adapter import resolve_adapter
from sqlbuild.executor.load_privileges.constants import SINK_WRITE_NEEDS
from sqlbuild.executor.load_privileges.types import SinkWrites
from sqlbuild.executor.load_sessions.constants import DUCKDB_BACKED_ADAPTERS


def sink_destinations(
    *, plan: PlanOutput, sinks: Mapping[str, SinkWrites]
) -> dict[str, dict[str, tuple[LoadDestination, ...]]]:
    """Each planned sink's destinations, grouped by the connection it writes through."""

    reloads: dict[str, bool] = {entry.name: entry.reload for entry in plan.sink_entries}
    destinations: dict[str, dict[str, tuple[LoadDestination, ...]]] = {}
    for name, (connection, _, _, tables, strategy) in sinks.items():
        if name not in reloads:
            continue
        destinations.setdefault(connection, {})[name] = tuple(
            LoadDestination(
                database=database,
                schema=schema,
                table=table,
                needs=SINK_WRITE_NEEDS.get(strategy, SINK_WRITE_NEEDS[None]),
                reload=reloads[name],
            )
            for database, schema, table in tables
        )
    return destinations


def checking_adapter(*, kind: str | None) -> BaseAdapter | None:
    """The built-in adapter of a sink connection's `kind` when it checks load privileges."""

    if kind is None or kind in DUCKDB_BACKED_ADAPTERS:
        return None
    try:
        adapter: BaseAdapter = resolve_adapter(adapter_name=kind)
    except AdapterUserError:
        return None
    if type(adapter).check_load_privileges is StrictAdapter.check_load_privileges:
        return None
    return adapter
