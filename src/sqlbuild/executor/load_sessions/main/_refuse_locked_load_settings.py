"""Refuse loads on a ClickHouse server that locks a setting SQLLoad needs, before SQLLoad runs."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions._helpers.load_settings import with_load_settings
from sqlbuild.executor.load_sessions.constants import CLICKHOUSE_ADAPTER


def refuse_locked_load_settings(*, adapter: BaseAdapter, config: dict[str, object]) -> None:
    """Connect as the loads do, so a server locking one of SQLLoad's settings raises `A724` here."""

    if adapter.adapter_name != CLICKHOUSE_ADAPTER:
        return
    connection: Any = adapter.connect(with_load_settings(adapter=adapter, config=dict(config)))
    adapter.close(connection)
