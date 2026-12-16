"""The cursor window a loader that writes its own table reads, as SQLLoad's read names one."""

from __future__ import annotations

from datetime import date, datetime
from decimal import Decimal
from typing import Any

from sqlbuild._native import SourceEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.load._helpers.relation_refs import build_relation_ref
from sqlbuild.executor.load.constants import (
    CURSOR_VALUE_TYPES,
    TIMESTAMP_NTZ_TYPE,
    TIMESTAMP_TZ_TYPE,
)
from sqlbuild.executor.load.models import LoadRuntimeParams


def self_managed_cursor_read(
    *,
    source_entry: SourceEntry,
    runtime: LoadRuntimeParams,
    adapter: BaseAdapter,
    connection: Any,
    statement_recorder: StatementRecorder,
) -> dict[str, object]:
    """The read's `cursor`: the flags, else the target's maximum; unbounded without a column."""

    if source_entry.cursor_column is None:
        return {"column": None, "start": None, "end": None, "column_type": None}
    start: object | None = (
        runtime.start_cursor_ts if runtime.start_cursor_ts is not None else runtime.start_cursor_int
    )
    end: object | None = (
        runtime.end_cursor_ts if runtime.end_cursor_ts is not None else runtime.end_cursor_int
    )
    if start is None and not runtime.is_reload and source_entry.cursor_column is not None:
        start = build_relation_ref(
            adapter=adapter,
            connection=connection,
            source_entry=source_entry,
            statement_recorder=statement_recorder,
        ).max(adapter.render_identifier(source_entry.cursor_column))
    return {
        "column": source_entry.cursor_column,
        "start": _text(start),
        "end": _text(end),
        "column_type": _column_type(runtime=runtime, start=start),
    }


def _column_type(*, runtime: LoadRuntimeParams, start: object | None) -> str | None:
    """A timestamp flag's window is aware UTC; else the type of the target's maximum, if known."""

    if runtime.start_cursor_ts is not None or runtime.end_cursor_ts is not None:
        return TIMESTAMP_TZ_TYPE
    if isinstance(start, datetime):
        return TIMESTAMP_TZ_TYPE if start.tzinfo is not None else TIMESTAMP_NTZ_TYPE
    return next((kind for python, kind in CURSOR_VALUE_TYPES if isinstance(start, python)), None)


def _text(value: object | None) -> str | None:
    if value is None:
        return None
    if isinstance(value, (date, datetime)):
        return value.isoformat()
    if isinstance(value, Decimal):
        return format(value, "f")
    return str(value)
