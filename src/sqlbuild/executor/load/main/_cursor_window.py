"""Refusing a cursor window that a loader the run loads cannot take."""

from __future__ import annotations

from collections.abc import Iterable

from sqlbuild._native import SourceEntry
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load._helpers.execution import row_write_entry
from sqlbuild.executor.load._helpers.loader_windows import declared_cursor_type, loader_window
from sqlbuild.executor.load.types import CursorWindow


def refuse_unusable_windows(
    *,
    loaders: Iterable[tuple[str, str | None, SourceEntry | None]],
    window: CursorWindow,
    dialect: str,
) -> None:
    """Refuse a cursor `window` one of `loaders`, as (name, cursor_column, source), can't take."""

    if all(value is None for value in window):
        return
    listed: list[tuple[str, str | None, SourceEntry | None]] = list(loaders)
    names: list[str] = sorted({name for name, cursor_column, _ in listed if cursor_column is None})
    if names:
        quoted: str = ", ".join(f"'{name}'" for name in names)
        raise ExecutorInputError(
            f"--start-cursor/--end-cursor set a cursor window, but loader {quoted} "
            "declares no cursor_column, so the window would not apply to it",
            help="set cursor_column on the @loader, or leave its source out with --exclude",
        )
    for name, cursor_column, source in listed:
        if source is None or row_write_entry(source).write_strategy is None:
            continue
        declared: str | None = declared_cursor_type(source=source, cursor_column=cursor_column)
        _ = loader_window(
            loader=name,
            cursor=(cursor_column, declared),
            window=window,
            dialect=dialect,
        )
