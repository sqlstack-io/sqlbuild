"""Types for source loader execution."""

from __future__ import annotations

from datetime import datetime

type CursorWindow = tuple[datetime | None, datetime | None, int | None, int | None]
