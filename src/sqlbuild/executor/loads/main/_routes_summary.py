"""How a load's tables moved their rows, as one line."""

from __future__ import annotations

from collections import Counter
from collections.abc import Sequence

from sqlbuild.executor.loads.models import LoadedTable


def routes_summary(*, tables: Sequence[LoadedTable]) -> str | None:
    """The route every routed table took, or each route with how many took it; `None` with none."""
    counts: Counter[str] = Counter(table.route for table in tables if table.route is not None)
    if len(counts) <= 1:
        return next(iter(counts), None)
    return ", ".join(f"{count} {route}" for route, count in counts.items())
