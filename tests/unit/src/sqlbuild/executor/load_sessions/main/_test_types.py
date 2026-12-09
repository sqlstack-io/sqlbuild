from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class SessionLoadTestCase:
    description: str
    files: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[int, str], ...]


@dataclass(frozen=True)
class UnsupportedAdapterTestCase:
    description: str
    adapter_name: str
    expected_error_fragment: str


@dataclass(frozen=True)
class CommittedRowsTestCase:
    description: str
    # Each source's one CSV file, as (source name, file text).
    sources: tuple[tuple[str, str], ...]
    expected_final_total: int


@dataclass(frozen=True)
class LoadSessionTagsTestCase:
    description: str
    # The tags every statement SQLLoad's threads send names.
    expected_tags: dict[str, str]
