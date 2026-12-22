"""The tables a load is asked for, SQLLoad's report of each, and why a plan leaves some out."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlbuild._native import LoadPlanEntry, SourceEntry
from sqlbuild.executor.loads.constants import PLAN_ERRORS_HEADING
from sqlbuild.executor.loads.models import LoadedTable


def missing_message(*, load: str, missing: list[str], planned: list[str]) -> str:
    """Why sources `load` fills can't be read: it loads no table into any of `missing`."""
    sources: str = ", ".join(f"'{source}'" for source in missing)
    loaded: str = ", ".join(planned) or "no tables"
    return f"load '{load}' loads no table into {sources}; its tables load into {loaded}"


def missing_help(*, lines: list[str]) -> str:
    """SQLLoad's own account of the tables it couldn't plan, else how to include a table."""
    if any(line.startswith(PLAN_ERRORS_HEADING) for line in lines):
        return "SQLLoad's plan:\n" + "\n".join(lines)
    return "read a table the load includes, or include the table in the load"


def required_tables(*, entry: LoadPlanEntry, source_map: Mapping[str, SourceEntry]) -> list[str]:
    """The tables `entry` must load: those of every source its load fills, or its selected ones."""
    if not entry.every_table:
        return _source_tables(names=entry.sources, source_map=source_map)
    return sorted(
        source.table or name for name, source in source_map.items() if source.load == entry.name
    )


def selected_tables(*, entry: LoadPlanEntry, source_map: Mapping[str, SourceEntry]) -> list[str]:
    """What SQLLoad selects: nothing, which is every table, or the selected sources' tables."""
    if entry.every_table:
        return []
    return _source_tables(names=entry.sources, source_map=source_map)


def _source_tables(*, names: tuple[str, ...], source_map: Mapping[str, SourceEntry]) -> list[str]:
    return [source_map[name].table or name for name in names]


def loaded_tables(*, report: dict[str, Any]) -> tuple[LoadedTable, ...]:
    """Each table of SQLLoad's run `report`: its rows, or why it failed."""
    return tuple(
        LoadedTable(
            table=table["table"],
            rows=table["rows"],
            error=table["error"],
            changes=tuple(table["changes"]),
            retryable=table["retryable"],
            warnings=tuple(table["warnings"]),
            route=table["route"],
        )
        for table in report["tables"]
    )
