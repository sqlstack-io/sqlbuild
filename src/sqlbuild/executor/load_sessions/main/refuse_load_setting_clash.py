"""Refuse a run whose loads' ClickHouse connection sets a setting SQLLoad pins otherwise."""

from __future__ import annotations

from sqlbuild._native import sqlload_clickhouse_load_settings
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.executor.load_sessions._helpers.load_settings import own_settings, setting_text
from sqlbuild.executor.load_sessions.constants import (
    CLICKHOUSE_ADAPTER,
    LOAD_SETTING_CONFLICT_CODE,
)


def refuse_load_setting_clash(
    *,
    adapter: BaseAdapter,
    config: dict[str, object],
    connection: str | None,
    target: str | None,
) -> None:
    """Raise when the loads' ClickHouse connection sets a setting SQLLoad pins otherwise."""

    if adapter.adapter_name != CLICKHOUSE_ADAPTER:
        return
    own: dict[str, object] = own_settings(config)
    clashes: list[str] = [
        f"{name} = {setting_text(own[name])}, but SQLLoad loads with {name} = {value}"
        for name, value in sorted(sqlload_clickhouse_load_settings())
        if name in own and setting_text(own[name]).lower() != value.lower()
    ]
    if not clashes:
        return
    where: str = (
        f"[connections.{connection}] settings"
        if connection is not None
        else "the project's connection settings"
        if target is None
        else f"the connection settings of target '{target}'"
    )
    raise AdapterUserError(
        f"{where} set " + "; ".join(clashes),
        code=LOAD_SETTING_CONFLICT_CODE,
        help=f"Remove it from {where}, or use a separate connection for loads.",
    )
