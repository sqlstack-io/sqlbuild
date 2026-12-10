"""The connection a load writes its destination through."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.main._load_config import load_config


@contextmanager
def load_connection(
    *,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    loader_connection_config: dict[str, object] | None,
) -> Iterator[tuple[dict[str, object], Any]]:
    """The `loader_connection` opened for one load, else the build's own config and connection."""

    if loader_connection_config is None:
        yield connection_config, connection
        return
    config: dict[str, object] = load_config(
        adapter=adapter,
        connection_config=connection_config,
        loader_connection_config=loader_connection_config,
    )
    opened: Any = adapter.connect(dict(config))
    try:
        yield config, opened
    finally:
        adapter.close(opened)
