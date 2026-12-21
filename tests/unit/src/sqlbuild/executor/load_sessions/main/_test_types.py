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
class SharedMemoryTestCase:
    description: str
    # How many loads run at once, each holding its reservation until all have read the budget.
    loads: int
    # What the loads at once reserve together, as a multiple of what one reserves alone.
    expected_reserved_multiple: int


@dataclass(frozen=True)
class TableDoneTestCase:
    description: str
    # Each source's one CSV file, as (source name, file text).
    sources: tuple[tuple[str, str], ...]
    # The warehouse's SQL run before the load, such as a table a source's types clash with.
    setup: str
    # What `on_table` hears for each table, by destination table: (rows, failed).
    expected_outcomes: dict[str, tuple[int | None, bool]]


@dataclass(frozen=True)
class LoadSessionTagsTestCase:
    description: str
    # The tags every statement SQLLoad's threads send names.
    expected_tags: dict[str, str]


@dataclass(frozen=True)
class InPlaceLoadTestCase:
    description: str
    # The Snowflake connection's settings, with `ENDPOINT` for the stub bucket's URL.
    connection_config: dict[str, object]
    # The loads the session runs: `sources` for a `load:`, `python_tables` for a loader.
    loads: str
    # Text the plan shows, statements sent, and statements never sent.
    expected_plan: tuple[str, ...]
    expected_sent: tuple[str, ...]
    expected_unsent: tuple[str, ...]
    # Text of the error the load fails with; empty when it loads.
    expected_error: str
    # Settings appended to the load's source, such as `copy_to_internal_stage = true`.
    source_settings: str = ""


@dataclass(frozen=True)
class DatabricksSinkSessionTestCase:
    description: str
    # The Databricks connection's settings.
    connection_config: dict[str, object]
    # Text the plan of the sink, reading the model through the session, shows.
    expected_plan: str


@dataclass(frozen=True)
class DatabricksVolumeTestCase:
    description: str
    # The Databricks connection's settings.
    connection_config: dict[str, object]
    # The loads the session runs: `sources` for a `load:`, `python_tables` for a loader.
    loads: str
    # Text the plan shows; empty when planning fails.
    expected_plan: str
    # Text of the error planning fails with; empty when it plans.
    expected_error: str


@dataclass(frozen=True)
class LoadSettingClashTestCase:
    description: str
    adapter_name: str
    settings: dict[str, object]
    connection: str | None
    target: str | None
    expected_message: str | None
    expected_code: str | None


@dataclass(frozen=True)
class LoadSettingsTestCase:
    description: str
    adapter_name: str
    settings: dict[str, object]
    expected_settings: dict[str, object]
