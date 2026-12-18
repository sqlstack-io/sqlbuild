"""One loader's cursor window in its cursor's type, as SQLLoad takes it."""

from __future__ import annotations

from datetime import UTC, datetime, time

from sqlbuild._native import SourceEntry
from sqlbuild.adapter.contract.types import TypeFamily
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load.constants import CURSOR_WINDOW_HELP, TIME_CURSOR_FAMILIES
from sqlbuild.executor.load.models import LoaderCursorWindow
from sqlbuild.executor.load.types import CursorWindow


def declared_cursor_type(*, source: SourceEntry | None, cursor_column: str | None) -> str | None:
    """The type `source` declares for `cursor_column`, if it declares one."""

    if source is None or cursor_column is None:
        return None
    return next(
        (
            column.type
            for column in source.columns
            if column.name.casefold() == cursor_column.casefold()
        ),
        None,
    )


def loader_window(
    *,
    loader: str,
    cursor: tuple[str | None, str | None],
    window: CursorWindow,
    dialect: str,
) -> LoaderCursorWindow:
    """`window` for `loader`'s `cursor` (column, type): typed by family, empty without a column."""

    start_ts, end_ts, start_int, end_int = window
    column, cursor_type = cursor
    if column is None:
        return LoaderCursorWindow()
    if cursor_type is None or all(value is None for value in window):
        return LoaderCursorWindow(
            start_ts=_text(start_ts),
            end_ts=_text(end_ts),
            start_int=_text(start_int),
            end_int=_text(end_int),
        )
    family: TypeFamily = normalize_type(type_sql=cursor_type, dialect=dialect).family
    named: str = f"loader '{loader}' has cursor {column} of type {cursor_type}"
    integers: bool = start_int is not None or end_int is not None
    if family == TypeFamily.STRING:
        raise ExecutorInputError(
            f"{named}, which --start-cursor/--end-cursor can't bound: its values compare as text",
            help="leave its source out with --exclude",
        )
    if family == TypeFamily.INTEGER and not integers:
        raise ExecutorInputError(
            f"{named}, but --start-cursor/--end-cursor are timestamps", help=CURSOR_WINDOW_HELP
        )
    if family in TIME_CURSOR_FAMILIES and start_ts is None and end_ts is None:
        raise ExecutorInputError(
            f"{named}, but --start-cursor/--end-cursor are integers", help=CURSOR_WINDOW_HELP
        )
    if family == TypeFamily.DATE:
        return LoaderCursorWindow(
            start=_date_text(named=named, flag="--start-cursor", value=start_ts),
            end=_date_text(named=named, flag="--end-cursor", value=end_ts),
        )
    if family in TIME_CURSOR_FAMILIES or not integers:
        return LoaderCursorWindow(start=_text(start_ts), end=_text(end_ts))
    return LoaderCursorWindow(start=_text(start_int), end=_text(end_int))


def _date_text(*, named: str, flag: str, value: datetime | None) -> str | None:
    """`value` as a date, when it is midnight UTC."""

    if value is None:
        return None
    utc: datetime = value if value.tzinfo is None else value.astimezone(UTC)
    if utc.time() != time(0):
        raise ExecutorInputError(
            f"{named}, but {flag} {value.isoformat()} has a time of day",
            help=f"give a date, such as {utc.date().isoformat()}",
        )
    return utc.date().isoformat()


def _text(value: datetime | int | None) -> str | None:
    if value is None:
        return None
    return value.isoformat() if isinstance(value, datetime) else str(value)
