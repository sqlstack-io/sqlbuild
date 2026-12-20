"""A model sink's DuckDB or MotherDuck destination, as sessions on SQLBuild's own DuckDB."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.constants import DUCKDB_DATABASE_KEY
from sqlbuild.adapter.contract.types import BuiltinAdapter
from sqlbuild.adapter.discovery.main.resolve_adapter import resolve_adapter
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.loads._helpers.sink_files import attached_files, one_file, without_token
from sqlbuild.executor.loads.exceptions import SinkDestinationError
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
        yield _named(
            session=session,
            sessions=load_sessions(
                session=session,
                adapter=adapter,
                connection_config=connection_config,
                base_connection=connection,
                database=None,
                loads=SOURCE_LOADS,
                stages=False,
            ),
        )
        return
    if kind == BuiltinAdapter.DUCKDB.value and any(
        one_file(left=config.get(DUCKDB_DATABASE_KEY), right=attached)
        for attached in attached_files(connection_config=connection_config)
    ):
        raise SinkDestinationError(
            f"connection '{session}' names a DuckDB file the build's connection already "
            "attaches, which a sink can't open a second time; point the sink's connection at "
            "the build's own database file or at a file the build doesn't attach"
        )
    sink_adapter: BaseAdapter
    opened: Any
    try:
        sink_adapter = resolve_adapter(adapter_name=kind)
        opened = sink_adapter.connect(dict(config))
    except Exception as error:
        help_text: object = getattr(error, "help", None)
        detail: str = f"{error} ({help_text})" if help_text else str(error)
        reason: str = without_token(message=detail, config=config)
        raise SinkDestinationError(
            f"connection '{session}' could not be opened: {reason}"
        ) from None
    try:
        yield _named(
            session=session,
            sessions=load_sessions(
                session=session,
                adapter=sink_adapter,
                connection_config=config,
                base_connection=opened,
                database=None,
                loads=SOURCE_LOADS,
                stages=False,
            ),
        )
    finally:
        sink_adapter.close(opened)


def _named(*, session: str, sessions: dict[str, dict[str, object]]) -> dict[str, dict[str, object]]:
    """`sessions` with `session` described as the sink connection, as SQLLoad's errors name it."""

    sessions[session]["description"] = f"connection '{session}'"
    return sessions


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
    return one_file(
        left=config.get(DUCKDB_DATABASE_KEY), right=connection_config.get(DUCKDB_DATABASE_KEY)
    )
