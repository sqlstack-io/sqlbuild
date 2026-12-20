from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class MotherDuckBuildE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_table_name: str
    expected_row_count: int
    expected_stdout_fragments: tuple[str, ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class MotherDuckWarehouseCommentsE2ETestCase:
    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class MotherDuckSinkE2ETestCase:
    """Builds of a DuckDB model whose sink delivers into MotherDuck, and what the last leaves."""

    description: str
    sink_entry: str
    builds: tuple[tuple[str, ...], ...]
    expected_exit_codes: tuple[int, ...]
    expected_rows: tuple[tuple[object, ...], ...]
