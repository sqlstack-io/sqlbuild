"""Report a node's committed rows as each commit lands."""

from __future__ import annotations

from collections.abc import Callable


def rows_reporter(
    *, on_rows_written: Callable[[str, int], None] | None, label: str
) -> Callable[[int], None] | None:
    """`on_rows_written` hearing node `label`'s committed total, or None when nothing listens."""

    if on_rows_written is None:
        return None
    return lambda total: on_rows_written(label, total)
