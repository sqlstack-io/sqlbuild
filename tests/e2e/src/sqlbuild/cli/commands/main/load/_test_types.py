from dataclasses import dataclass, field


@dataclass(frozen=True)
class SourceLoaderStrategiesE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_countries: tuple[tuple[object, ...], ...]
    expected_webhook_event_counts: tuple[tuple[object, ...], ...]
    expected_order_events: tuple[tuple[object, ...], ...]
    expected_customers: tuple[tuple[object, ...], ...]
    expected_loader_status: tuple[tuple[object, ...], ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class SourceLoaderSchemaEvolutionE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class ChainedLoaderSelectionE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_raw_events_exists: bool
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class ChainedLoaderPruningE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_raw_events_exists: bool
    expected_intermediate_exists: bool
    expected_return_code: int = 0


@dataclass(frozen=True)
class ChainedLoaderFailureE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_ok_rows: tuple[tuple[object, ...], ...]
    expected_error_fragment: str
    expected_skip_fragment: str
    expected_return_code: int = 1
    expected_skip_row: str = ""
    """The skipped source's numbered row, which prints before the completion line."""


@dataclass(frozen=True)
class IntermediateLoaderStrategyE2ETestCase:
    description: str
    loader_py: str
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "load", "--select", "+raw_events")
    expected_return_code: int = 0


@dataclass(frozen=True)
class SourceOnlyIngressDependencyE2ETestCase:
    description: str
    setup_command: tuple[str, ...] | None
    command: tuple[str, ...]
    expected_return_code: int
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_error_fragment: str | None = None
    expected_intermediate_rows: tuple[tuple[object, ...], ...] = ()
    expected_terminal_rows: tuple[tuple[object, ...], ...] = ()
    expected_marker_exists: bool = False


@dataclass(frozen=True)
class SourceOnlyComplexIngressE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_return_code: int
    dependency_dir: str = ""
    decorator_import: str = ""
    decorator_name: str = ""
    expected_error_fragment: str | None = None
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    setup_commands: tuple[tuple[str, ...], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class LoaderWaffleShopE2ETestCase:
    description: str
    command: tuple[str, ...]
    run_count: int
    expected_order_count: int
    expected_customer_revenue_rows: tuple[tuple[object, ...], ...]
    expected_intermediate_counts: tuple[tuple[str, int], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class SourceLoaderErrorE2ETestCase:
    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_error_fragment: str
    expected_return_code: int = 1


@dataclass(frozen=True)
class LoaderRelationGuardE2ETestCase:
    description: str
    enforce_explicit: bool
    expected_warnings: tuple[str, ...]
    expected_final_line_prefix: str


@dataclass(frozen=True)
class IntermediateLoaderDefaultE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class HttpLoaderE2ETestCase:
    description: str
    loader_body: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class TemplatedConnectionLoadE2ETestCase:
    description: str
    url_variables: tuple[str, ...]
    expected_load_code: int
    expected_stderr_fragment: str
    expected_loaded: bool


@dataclass(frozen=True)
class NativeColumnTypesE2ETestCase:
    """Columns declared as DuckDB types, a loader module, and the columns and rows it creates."""

    description: str
    columns: tuple[tuple[str, str], ...]
    loader: str
    expected_types: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SelfManagedCursorWindowE2ETestCase:
    """Two loads of a self-managed cursor loader on `cursor_column`, and the window each one saw."""

    description: str
    cursor_column: str
    first_command: tuple[str, ...]
    second_command: tuple[str, ...]
    expected_windows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoaderCursorWindowRefusalE2ETestCase:
    """A window flag on a selection with a loader without cursor_column, or with no cursor."""

    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_return_code: int
    expected_error_fragment: str
    expected_loaded_tables: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class MixedCursorBuildE2ETestCase:
    """Two builds of a loader without a cursor, a cursor loader and a cursor model, then a load."""

    description: str
    first_order_ids: tuple[int, int, int]
    second_order_ids: tuple[int, int, int]
    window: tuple[str, ...]
    expected_plan_fragment: str
    expected_orders: tuple[tuple[object, ...], ...]
    expected_daily_orders: tuple[tuple[object, ...], ...]
    expected_windows: tuple[str, ...]
    expected_load_error_fragment: str


@dataclass(frozen=True)
class SqlStageUnboundedLoaderE2ETestCase:
    """A windowed build of a SQL-stage loader without a cursor and a self-managed cursor loader."""

    description: str
    command: tuple[str, ...]
    expected_scores: tuple[tuple[object, ...], ...]
    expected_event_windows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoaderWindowSettingE2ETestCase:
    """A `@loader` option shaping SQLLoad's window on a loader that writes its own table."""

    description: str
    option: str
    expected_error_fragment: str


@dataclass(frozen=True)
class LoaderCursorBoundsE2ETestCase:
    """A full load of a `delete_insert` loader whose source declares `columns` over `values`, then
    a load bounded by `bounds`: its outcome, the loader's calls and the rows."""

    description: str
    columns: str
    values: str
    bounds: tuple[str, ...]
    expected_return_code: int
    expected_fragment: str
    expected_calls: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class IntermediateLoaderCursorBoundsE2ETestCase:
    """A full load through an intermediate loader with cursor `cursor_type` over `values`, then a
    load bounded by `bounds` that is refused: the message, the loader's calls and the rows."""

    description: str
    cursor_type: str
    values: str
    bounds: tuple[str, ...]
    expected_fragment: str
    expected_calls: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoaderNamingE2ETestCase:
    """A loader with `options` yielding `rows` into `raw_metrics`, whose sources file declares
    `columns`, after `setup` runs in its database: the table's columns and rows."""

    description: str
    options: str
    columns: tuple[tuple[str, str], ...]
    rows: str
    setup: str
    expected_columns: tuple[tuple[object, ...], ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoaderTableNamingE2ETestCase:
    """A loader with `options` filling a source whose `table:` is `table`: the load's exit code,
    a fragment of its output, and the tables it leaves."""

    description: str
    options: str
    table: str
    expected_return_code: int
    expected_fragment: str
    expected_tables: tuple[str, ...]


@dataclass(frozen=True)
class RerunLoadE2ETestCase:
    """A load over cursor window 2..5 with `--vars '{"batch": "b7"}'` that fails, then `sqb load`
    with `arguments`, `{run}` standing for the failed run: the loader's calls and the rows."""

    description: str
    arguments: tuple[str, ...]
    expected_calls: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ReturnedArrowLoaderE2ETestCase:
    description: str
    returned: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class NonFiniteUnnestLoaderE2ETestCase:
    description: str
    settings: str
    expected_return_code: int
    expected_fragment: str
    rows_sql: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class CaseTwinTypesE2ETestCase:
    description: str
    partitioned_yml: str
    expected_error: str
