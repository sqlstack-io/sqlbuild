"""Snowflake adapter models."""

from __future__ import annotations

from dataclasses import dataclass
from decimal import Decimal


@dataclass(frozen=True)
class UsageQuery:
    """One access-history read: its SQL and bound parameters."""

    sql: str
    params: tuple[object, ...]


@dataclass(frozen=True)
class CreditPrice:
    """A price per Snowflake credit in USD and where it came from: `rate_sheet` or `list_price`."""

    usd_per_credit: Decimal
    source: str


@dataclass(frozen=True)
class SnowflakeLoadCatalog:
    """One database's catalog as the session's roles see it; grants by (schema, table or "")."""

    roles: frozenset[str]
    secondary_roles: bool
    schemas: dict[str, str]
    tables: dict[tuple[str, str], str]
    grants: dict[tuple[str, str], tuple[tuple[str, str, str], ...]]
    load_id_tables: frozenset[tuple[str, str]]
