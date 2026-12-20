"""A model sink's DuckDB or MotherDuck destination, as sessions on SQLBuild's own DuckDB."""

from __future__ import annotations

import os
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.constants import DUCKDB_DATABASE_KEY
from sqlbuild.adapter.contract.types import BuiltinAdapter
from sqlbuild.adapter.discovery.main.resolve_adapter import resolve_adapter
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.loads.main._load_sessions import load_sessions


@contextmanager
def sink_destination_sessions(
    *,
    destination: tuple[str, str, dict[str, object]] | None,
    warehouse: tuple[BaseAdapter, dict[str, object], Any],
) -> Iterator[dict[str, dict[str, object]]]:
    """The session SQLLoad writes `destination` (session, kind, config) through, else none."""

    if destination is None:
        yield {}
        return
    session, kind, config = destination
    adapter, connection_config, connection = warehouse
    if _build_file(kind=kind, config=config, adapter=adapter, connection_config=connection_config):
        yield load_sessions(
            session=session,
            adapter=adapter,
            connection_config=connection_config,
            base_connection=connection,
            database=None,
            loads=SOURCE_LOADS,
            stages=False,
        )
        return
    sink_adapter: BaseAdapter = resolve_adapter(adapter_name=kind)
    opened: Any = sink_adapter.connect(dict(config))
    try:
        yield load_sessions(
            session=session,
            adapter=sink_adapter,
            connection_config=config,
            base_connection=opened,
            database=None,
            loads=SOURCE_LOADS,
            stages=False,
        )
    finally:
        sink_adapter.close(opened)


def _build_file(
    *,
    kind: str,
    config: dict[str, object],
    adapter: BaseAdapter,
    connection_config: dict[str, object],
) -> bool:
    """Whether a `kind` sink connection with `config` names the DuckDB file the build writes."""

    if not kind == adapter.adapter_name == BuiltinAdapter.DUCKDB.value:
        return False
    sink_file: object = config.get(DUCKDB_DATABASE_KEY)
    build_file: object = connection_config.get(DUCKDB_DATABASE_KEY)
    return (
        isinstance(sink_file, str)
        and isinstance(build_file, str)
        and os.path.realpath(sink_file) == os.path.realpath(build_file)
    )
