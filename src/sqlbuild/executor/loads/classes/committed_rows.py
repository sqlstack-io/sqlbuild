"""The rows a SQLLoad run has committed so far, as each commit reports its total."""

from __future__ import annotations

from collections.abc import Callable


class CommittedRows:
    """A run's `on_rows`: keeps the latest committed total and passes it on to `on_rows`."""

    def __init__(self, *, on_rows: Callable[[int], None] | None) -> None:
        self.total: int = 0
        self._on_rows: Callable[[int], None] | None = on_rows

    def __call__(self, total: int) -> None:
        self.total = total
        if self._on_rows is not None:
            self._on_rows(total)
