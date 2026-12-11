"""The connection and result store a loader's own results and fingerprints go through."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import AbstractContextManager, contextmanager
from typing import Any

from sqlbuild._native import TargetSettings
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.main._load_connection import load_connection
from sqlbuild.executor.node_results.classes.direct_store import DirectNodeResultStore
from sqlbuild.executor.node_results.main._direct_store import build_direct_node_result_store


@contextmanager
def loader_bookkeeping(
    *,
    adapter: BaseAdapter,
    connections: tuple[dict[str, object], Any, dict[str, object] | None],
    location: tuple[str | None, str | None],
    default_location: tuple[str | None, str | None],
    target_config: TargetSettings | None,
    write_lock: AbstractContextManager[Any] | None = None,
) -> Iterator[tuple[Any, DirectNodeResultStore]]:
    """Loaders' bookkeeping in `location`, through `loader_connection` when the target sets one."""

    connection_config, connection, loader_connection_config = connections
    with load_connection(
        adapter=adapter,
        connection_config=connection_config,
        connection=connection,
        loader_connection_config=loader_connection_config,
    ) as (_, opened):
        yield (
            opened,
            build_direct_node_result_store(
                adapter=adapter,
                connection=opened,
                database=location[0],
                schema=location[1],
                target_config=target_config,
                read_also=(default_location,),
                write_lock=write_lock,
            ),
        )
