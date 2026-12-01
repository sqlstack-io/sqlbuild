"""The rows a full rebuild wrote, read back from a Delta table's history."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from typing import Any, cast

from sqlbuild.adapters.databricks.constants import (
    CLONE_HISTORY_OPERATION,
    FULL_WRITE_HISTORY_OPERATIONS,
    HISTORY_METRICS_COLUMN,
    HISTORY_OPERATION_COLUMN,
    METRIC_PAIR_WIDTH,
    OUTPUT_ROWS_METRIC,
    ROW_PRESERVING_HISTORY_OPERATIONS,
)


def rebuilt_rows(
    *,
    columns: Sequence[str],
    rows: Sequence[Sequence[Any]],
    count_rows: Callable[[], int | None],
) -> int | None:
    """The newest full write's output rows, past only row-preserving commits; None otherwise.

    A clone's history records the files it copied, not rows, so a table promoted by a clone is
    counted with ``count_rows``.
    """

    if HISTORY_OPERATION_COLUMN not in columns or HISTORY_METRICS_COLUMN not in columns:
        return None
    operation_at: int = columns.index(HISTORY_OPERATION_COLUMN)
    metrics_at: int = columns.index(HISTORY_METRICS_COLUMN)
    for row in rows:
        operation: str = str(row[operation_at]).upper()
        if operation in ROW_PRESERVING_HISTORY_OPERATIONS:
            continue
        if operation == CLONE_HISTORY_OPERATION:
            return count_rows()
        if operation not in FULL_WRITE_HISTORY_OPERATIONS:
            return None
        value: object | None = _metric(metrics=row[metrics_at], key=OUTPUT_ROWS_METRIC)
        return int(str(value)) if value is not None and str(value).isdigit() else None
    return None


def _metric(*, metrics: object, key: str) -> object | None:
    """One operation metric; the connector returns a map as a dict or as key-value pairs."""

    if isinstance(metrics, dict):
        return cast("dict[object, object]", metrics).get(key)
    if isinstance(metrics, list | tuple):
        for pair in cast("Sequence[object]", metrics):
            if isinstance(pair, list | tuple) and len(pair) == METRIC_PAIR_WIDTH and pair[0] == key:
                return pair[1]
    return None
