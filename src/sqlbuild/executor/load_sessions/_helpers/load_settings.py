"""The ClickHouse settings a load runs with, as the pinned SQLLoad publishes them."""

from __future__ import annotations

from sqlbuild._native import sqlload_clickhouse_load_settings
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.load_sessions.constants import CLICKHOUSE_ADAPTER, SETTINGS_KEY


def with_load_settings(*, adapter: BaseAdapter, config: dict[str, object]) -> dict[str, object]:
    """`config` with SQLLoad's settings over its own on ClickHouse; elsewhere `config`."""

    if adapter.adapter_name != CLICKHOUSE_ADAPTER:
        return config
    own: dict[str, object] = own_settings(config)
    return {**config, SETTINGS_KEY: {**own, **dict(sqlload_clickhouse_load_settings())}}


def own_settings(config: dict[str, object]) -> dict[str, object]:
    """The `settings` table `config` sets, else none."""

    settings: object = config.get(SETTINGS_KEY)
    if not isinstance(settings, dict):
        return {}
    return {str(name): value for name, value in settings.items()}


def setting_text(value: object) -> str:
    """A setting's value as ClickHouse reads it: a boolean as `1` or `0`."""

    if isinstance(value, bool):
        return str(int(value))
    return str(value).strip()
