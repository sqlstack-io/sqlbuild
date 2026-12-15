"""Describe Snowflake cost-collection failures and price credits the project leaves unpriced."""

from __future__ import annotations

import json
from datetime import UTC, datetime
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Any

from sqlbuild.adapters.snowflake.constants import (
    ACCOUNT_SQL,
    CREDIT_PRICE_CACHE_FILE,
    DEFAULT_LIST_PRICE_EDITION,
    FALLBACK_LIST_PRICE_REGION,
    LIST_PRICE_EDITIONS,
    LIST_PRICE_RETRY_SECONDS,
    LIST_PRICE_SOURCE,
    LIST_PRICES,
    RATE_SHEET_CURRENCY,
    RATE_SHEET_SOURCE,
    RATE_SHEET_SQL,
)
from sqlbuild.adapters.snowflake.models import CreditPrice

_FAILURE_DETAIL_LIMIT: int = 200


def cost_failure_cause(error: Exception) -> str:
    """Name a cost-collection failure by type and its message on one bounded line."""

    detail: str = " ".join(str(error).split())
    if not detail:
        return type(error).__name__
    if len(detail) > _FAILURE_DETAIL_LIMIT:
        detail = f"{detail[: _FAILURE_DETAIL_LIMIT - 3]}..."
    return f"{type(error).__name__}: {detail}"


def list_price(*, region: str | None, edition: str = DEFAULT_LIST_PRICE_EDITION) -> CreditPrice:
    """The list price for `region` and `edition`, per Snowflake's price table of 2026-11-20."""

    name: str = (region or "").rsplit(".", 1)[-1].upper()
    prices: tuple[str, str, str] = LIST_PRICES.get(name, LIST_PRICES[FALLBACK_LIST_PRICE_REGION])
    edition_name: str = edition if edition in LIST_PRICE_EDITIONS else DEFAULT_LIST_PRICE_EDITION
    return CreditPrice(Decimal(prices[LIST_PRICE_EDITIONS.index(edition_name)]), LIST_PRICE_SOURCE)


def resolve_credit_price(
    *, connection: Any, cache_dir: Path | None, now: datetime | None = None
) -> CreditPrice:
    """The rate-sheet price, else the list price; kept per account and role."""

    row: tuple[Any, ...] = (*(_account(connection=connection) or ()), None, None, None, None)
    account, region, role, secondary = row[:4]
    if not account:
        return _rate_sheet(connection=connection) or list_price(region=region)
    moment: datetime = now or datetime.now(UTC)
    key: str = f"{account}|{role}|{secondary}"
    held: dict[str, Any] = {
        k: v for k, v in _read_cache(cache_dir).items() if _kept_price(entry=v, now=moment)
    }
    kept: CreditPrice | None = _kept_price(entry=held.get(key), now=moment)
    if kept is not None:
        return kept
    price: CreditPrice = _rate_sheet(connection=connection) or list_price(region=region)
    held[key] = [str(price.usd_per_credit), price.source, moment.isoformat()]
    _write_cache(cache_dir=cache_dir, entries=held)
    return price


def _fetchone(*, connection: Any, sql: str) -> tuple[Any, ...] | None:
    cursor: Any = connection.cursor()
    try:
        cursor.execute(sql)
        row: tuple[Any, ...] | None = cursor.fetchone()
        return row
    finally:
        cursor.close()


def _account(*, connection: Any) -> tuple[Any, ...] | None:
    """The account locator and region; none when Snowflake refuses the read."""

    from snowflake.connector.errors import DatabaseError

    try:
        return _fetchone(connection=connection, sql=ACCOUNT_SQL)
    except DatabaseError:
        return None


def _rate_sheet(*, connection: Any) -> CreditPrice | None:
    """The rate sheet's newest USD compute price; none without an organisation role to read it."""

    from snowflake.connector.errors import DatabaseError

    try:
        row: tuple[Any, ...] | None = _fetchone(connection=connection, sql=RATE_SHEET_SQL)
    except DatabaseError:
        return None
    if not row or row[0] is None or str(row[1] or "").upper() != RATE_SHEET_CURRENCY:
        return None
    try:
        rate: Decimal = Decimal(str(row[0]))
    except InvalidOperation:
        return None
    return CreditPrice(rate, RATE_SHEET_SOURCE) if rate > 0 else None


def _kept_price(*, entry: Any, now: datetime) -> CreditPrice | None:
    """A cache entry's price: a rate sheet's for its UTC day, a list price's for the next hour."""

    try:
        rate, source, read_at = entry
        price: CreditPrice = CreditPrice(Decimal(str(rate)), str(source))
        read: datetime = datetime.fromisoformat(str(read_at))
        age: float = (now - read).total_seconds()
    except (ValueError, TypeError, InvalidOperation):
        return None
    if source == RATE_SHEET_SOURCE:
        return price if read.date() == now.date() else None
    return price if age < LIST_PRICE_RETRY_SECONDS else None


def _read_cache(cache_dir: Path | None) -> dict[str, Any]:
    if cache_dir is None:
        return {}
    try:
        held: Any = json.loads((cache_dir / CREDIT_PRICE_CACHE_FILE).read_text())
    except (OSError, ValueError):
        return {}
    return held if isinstance(held, dict) else {}


def _write_cache(*, cache_dir: Path | None, entries: dict[str, Any]) -> None:
    if cache_dir is None:
        return
    try:
        cache_dir.mkdir(parents=True, exist_ok=True)
        (cache_dir / CREDIT_PRICE_CACHE_FILE).write_text(json.dumps(entries))
    except OSError:
        return
