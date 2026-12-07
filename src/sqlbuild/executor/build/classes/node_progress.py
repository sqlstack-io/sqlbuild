"""What each build node has reported doing while it runs."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import replace

from sqlbuild._native import CompiledObjectKey
from sqlbuild.executor.build.models import BuildCallbacks


class NodeProgress:
    """The rows each node last reported writing, so a node that then raises still reports them."""

    def __init__(self, callbacks: BuildCallbacks) -> None:
        self._forward: Callable[[str, int], None] | None = callbacks.on_rows_written
        self._rows: dict[str, int] = {}
        self.callbacks: BuildCallbacks = replace(callbacks, on_rows_written=self)

    def rows(self, key: CompiledObjectKey) -> int | None:
        """The total node `key` last reported, or None when it reported none."""

        return self._rows.get(f"{key.resource_type}:{key.name}")

    def __call__(self, label: str, total: int) -> None:
        """Record node `label`'s committed total and pass it on."""

        self._rows[label] = total
        if self._forward is not None:
            self._forward(label, total)
