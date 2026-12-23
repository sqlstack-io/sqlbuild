"""Callbacks a load run calls, and the cursor window it reads."""

from __future__ import annotations

from typing import Protocol

type SqlloadWindow = tuple[tuple[str | None, str | None], tuple[str | None, str | None]]


class TableHeard(Protocol):
    """Hears each table a load finishes: its rows or error, and the required tables it is."""

    def __call__(
        self, *, table: str, rows: int | None, error: str | None, required: list[str]
    ) -> None: ...
