from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from tests.unit.src.sqlbuild.adapters.snowflake.inspection.helpers import FakeRelation


@dataclass(frozen=True)
class LoadPlanTestCase:
    """A selection's plan: the load it runs, what it loads, and a line of SQLLoad's plan of it."""

    description: str
    selector: str
    expected_load: tuple[str, bool, tuple[str, ...]]
    expected_line_fragment: str


@dataclass(frozen=True)
class LoadBuildTestCase:
    """Files landed before each build, and the rows the model reads after the last."""

    description: str
    landed: tuple[tuple[tuple[str, str], ...], ...]
    expected_rows: tuple[tuple[int, str], ...]


@dataclass(frozen=True)
class ChangedFileLoadTestCase:
    """A loaded file rewritten under one `on_changed_files`: each build's exit code, ids loaded."""

    description: str
    setting: str
    expected_exit_codes: tuple[int, int]
    # What the second build says of the rewritten file; empty when it says nothing.
    expected_second_output: str
    expected_ids: tuple[int, ...]


@dataclass(frozen=True)
class MissingPartitionTestCase:
    """A loaded day whose folder left, planned under one `on_missing_partitions` setting."""

    description: str
    setting: str
    expected_warned: bool


@dataclass(frozen=True)
class WindowedLoadTestCase:
    """A cursor window over a daily load: its plan line and the days a build loads."""

    description: str
    window: tuple[str, str]
    expected_plan_fragment: str
    expected_ids: tuple[int, ...]
    day_type: str = "bigint"
    # Each day's folder name, formatted with the day N.
    folder: str = "{day}"


@dataclass(frozen=True)
class RefusedLoadTestCase:
    """A daily load a build can't run: its build flags, the days landed, and why it fails."""

    description: str
    args: tuple[str, ...]
    days: int
    expected_fragment: str


@dataclass(frozen=True)
class TargetConnectionTestCase:
    """Folders a target's `[targets.dev.connections.landing]` points the load at, by config file."""

    description: str
    # Each (config file, folder under the test's root) appended in order.
    roots: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[int, str], ...]


@dataclass(frozen=True)
class InPlaceRouteTestCase:
    """`sqb plan` on files in S3 through a Snowflake session on this connection."""

    description: str
    connection_config: dict[str, object]
    # YAML lines added to the files load, such as its `in_place_only`.
    load_lines: str
    # YAML lines added under the source, such as its `columns` and their pinned types.
    column_lines: str
    # The bucket's files under `src/`: key to text.
    files: tuple[tuple[str, str], ...]
    expected_line_fragment: str
    expected_exit_code: int
    expected_completion: str


@dataclass(frozen=True)
class TargetDatabaseTestCase:
    """`sqb plan` of a Snowflake `table_name` source when only the target names the database."""

    description: str
    relation: FakeRelation
    # The scope every metadata lookup must name.
    expected_scope: str


@dataclass(frozen=True)
class StageConnectionTestCase:
    """`sqb plan` of S3 files through a Snowflake `load_method` naming a stage connection."""

    description: str
    # TOML lines the stage connection adds to its bucket, region and endpoint.
    stage_keys: str
    expected_signer: str


@dataclass(frozen=True)
class MissingTableTestCase:
    """A model reading a source named after a table the load doesn't load."""

    description: str
    command: str
    expected_fragment: str


@dataclass(frozen=True)
class PhysicalTableTestCase:
    """A source the load fills by its physical table, and the model reading it after a build."""

    description: str
    sources_yml: str
    source: str
    expected_edge: tuple[str, str]
    expected_rows: tuple[tuple[int, str], ...]
    # SQL run in the project database before the build, such as same-named tables elsewhere.
    decoys: str = "SELECT 1"


@dataclass(frozen=True)
class UnmatchedTableTestCase:
    """A load table and a source that don't meet, refused when compiling."""

    description: str
    sources_yml: str
    expected_fragment: str


@dataclass(frozen=True)
class DependsOnEdgeTestCase:
    """A load's `depends_on` and the edges into the load the project's DAG then has, and lacks."""

    description: str
    depends_on: str
    models: tuple[tuple[str, str], ...]
    expected_edges: frozenset[tuple[str, str]]
    unexpected_edges: frozenset[tuple[str, str]]


@dataclass(frozen=True)
class DependsOnRefusalTestCase:
    """A load's `depends_on` that compiling refuses, with any files and settings it needs."""

    description: str
    depends_on: str
    expected_fragment: str
    files: tuple[tuple[str, str], ...] = ()
    project_settings: str = ""


@dataclass(frozen=True)
class RoundTripLoadTestCase:
    """A files load fed by Python that reads SQL: its producers, each build's prepared order id and
    export file, and after each build whether it passed, `order_summary`'s rows and how many of the
    load's runs succeeded."""

    description: str
    depends_on: str
    producers: tuple[tuple[str, str], ...]
    runs: tuple[tuple[int, str], ...]
    expected_outcomes: tuple[tuple[bool, tuple[tuple[Any, ...], ...], int], ...]


@dataclass(frozen=True)
class RoundTripPlanTestCase:
    """A plan of the round-trip project after `builds_first` builds (none leaves its landing folder
    empty), and whether it says the load lists its files later."""

    description: str
    depends_on: str
    producers: tuple[tuple[str, str], ...]
    export: str
    builds_first: int
    args: tuple[str, ...]
    expected_listed_later: bool


@dataclass(frozen=True)
class RoundTripSelectionTestCase:
    """A build of the round-trip project after one full build, and what its summary says ran."""

    description: str
    args: tuple[str, ...]
    expected_summary: str
    expected_rows: tuple[tuple[Any, ...], ...]


@dataclass(frozen=True)
class AssetDependencyBuildTestCase:
    """A build of a load depending on an asset and a model: its selection, what ran and loaded."""

    description: str
    args: tuple[str, ...]
    asset_file: str
    expected_summary: str
    expected_python_results: frozenset[tuple[str, str]]
    rows_sql: str
    expected_rows: tuple[tuple[Any, ...], ...]
    depends_on: str = "[asset:export_orders, model:prep]"
    fixture_files: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class DagsterLoadPassThroughTestCase:
    """A Dagster definition over a project whose loads depend on an asset, through a chain."""

    description: str
    expected_dependencies: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class DeltaCompileTestCase:
    """A load's `depends_on`, and what a compile after an unrelated model edit says it did."""

    description: str
    depends_on: str
    expected_line: str


@dataclass(frozen=True)
class ExistingNamesTestCase:
    """A load into a `raw` schema another tool may have filled, and the table it leaves there."""

    description: str
    existing: tuple[str, ...]
    sources_yml: str
    args: tuple[str, ...]
    expected_exit: int
    expected_table: str
    expected_columns: tuple[str, ...]
    expected_rows: tuple[tuple[Any, ...], ...] = ()
    expected_fragment: str = ""
    files: tuple[tuple[str, str], ...] = ()
    landed: tuple[tuple[str, str], ...] = ()
    models: tuple[tuple[str, str], ...] = ()
    expected_reads: tuple[tuple[str, tuple[tuple[Any, ...], ...]], ...] = ()


@dataclass(frozen=True)
class CaseOnlyColumnTestCase:
    """A source column declared one way and read another, and what compiling says."""

    description: str
    adapter: str
    connection: str
    declared: str
    read: str
    expected_exit: int
    expected_fragments: tuple[str, ...]
    unexpected_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class RaisedAfterCommitTestCase:
    """A load whose run raises after its rows committed, and the rows its failure reports: None
    when nothing committed."""

    description: str
    landed: tuple[tuple[str, str], ...]
    expected_rows_loaded: int | None


@dataclass(frozen=True)
class TableReadersTestCase:
    """A load that raises after its table loaded, the build's flags, and how long its run waits
    for the table's reader to start: it can only start early when the build runs nodes at once."""

    description: str
    args: tuple[str, ...]
    reader_wait_seconds: float
    expected_started_early: bool


@dataclass(frozen=True)
class CancelledPlanTestCase:
    """A build cancelled as its load plans, the plan then failing, and what the build reports."""

    description: str
    expected_fragment: str


@dataclass(frozen=True)
class InterruptedLoadTestCase:
    """A Ctrl+C right after a load finished its table, and the readers that start anyway."""

    description: str
    expected_readers: tuple[str, ...]


@dataclass(frozen=True)
class TypeChangeRebuildTestCase:
    """A command run after a loaded column's declared type turns from JSON to VARIANT, which
    DuckDB changes only by rebuilding the table, and what it shows and leaves."""

    description: str
    args: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str
    # The loaded column's type and row count afterwards.
    expected_table: tuple[str, int]


@dataclass(frozen=True)
class WidenedLoaderTestCase:
    """An `@loader` yielding an int into a column it first landed as BOOLEAN, under the project's
    `auto_widen` and the loader's own keyword, and the column it leaves."""

    description: str
    project_settings: str
    loader_keywords: str
    expected_exit_code: int
    expected_fragment: str
    # The column's type and row count afterwards.
    expected_table: tuple[str, int]
