from dataclasses import dataclass, field


@dataclass(frozen=True)
class SnowflakeCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0
    expected_schema_fragment: str = ""


@dataclass(frozen=True)
class SnowflakeDbtProfileE2ETestCase:
    description: str
    schema_prefix: str
    expected_toml_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnowflakeNodeResultE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeBuildE2ETestCase:
    description: str
    expected_table_name: str
    expected_row_count: int
    expected_udf_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_python_udf_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    command: tuple[str, ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeSourceLoaderStrategiesE2ETestCase:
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
class SnowflakeSourceLoaderSchemaEvolutionE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeIntermediateDagStrategyE2ETestCase:
    description: str
    loader_py: str
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "load", "--select", "+raw_events")
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeDiffE2ETestCase:
    description: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeCloneE2ETestCase:
    description: str
    default_command: tuple[str, ...]
    hard_copy_command: tuple[str, ...]
    expected_default_stdout_fragments: tuple[str, ...]
    expected_hard_copy_stdout_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnowflakeCloneOriginViewE2ETestCase:
    description: str
    # What production holds where the project builds `stg_orders` as a table.
    origin_sql: tuple[str, ...]
    expected_return_code: int
    expected_stdout_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnowflakeScenarioLocalReplayE2ETestCase:
    description: str
    model_sql: str
    scenario_sql: str
    expected_stdout_fragments: tuple[str, ...]
    expected_return_code: int = 0
    scenario_name: str = "transpilable_event_rollup"
    expected_local_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    local_rows_sql: str = ""


@dataclass(frozen=True)
class SnowflakeDbtScenarioLocalReplayE2ETestCase:
    description: str
    scenario_name: str
    expected_stdout_fragments: tuple[str, ...]
    expected_return_code: int = 0
    expected_local_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    local_rows_sql: str = ""


@dataclass(frozen=True)
class SnowflakeScenarioRemoteE2ETestCase:
    description: str
    expected_stdout_fragments: tuple[str, ...]
    expected_retained_suffix_counts: dict[str, int]
    expected_row_counts_by_suffix: dict[str, int]


@dataclass(frozen=True)
class SnowflakeSnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnowflakeSnapshotApplyE2ETestCase:
    description: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnowflakeSourceDeferralE2ETestCase:
    description: str
    expected_model_rows: tuple[tuple[object, ...], ...]
    expected_loader_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "build", "--select", "stg_orders")
    expected_return_code: int = 0


@dataclass(frozen=True)
class SnowflakeLoaderNamingE2ETestCase:
    """A loader with `options` yielding `x_P` into `raw_metrics`, whose sources file declares
    `columns` and names its table in `table_line`, after `setup` runs in its schema (`{relation}`
    is the table's name): the table's columns and the rows `select` reads."""

    description: str
    options: str
    columns: tuple[tuple[str, str], ...]
    setup: str
    select: str
    expected_columns: tuple[tuple[object, ...], ...]
    expected_rows: tuple[tuple[object, ...], ...]
    table_line: str = ""


@dataclass(frozen=True)
class SnowflakeLayoutChangeE2ETestCase:
    """A model's clustering key, the key it changes to, and what plan, catalog and rows show."""

    description: str
    first_cluster_by: str
    changed_cluster_by: str
    expected_first_key: str
    expected_warning_codes: tuple[str, ...]
    expected_rebuilt_key: str
    expected_kept_order_ids: tuple[int, ...]
    expected_rebuilt_order_ids: tuple[int, ...]


@dataclass(frozen=True)
class SnowflakePreservedOwnTablesE2ETestCase:
    """A `preserve` target with a default schema, and the query a diff compares with its model."""

    description: str
    right_query_template: str
    expected_diff_exit_code: int
    expected_cleanup_fragment: str


@dataclass(frozen=True)
class SnowflakeWarehouseCommentsE2ETestCase:
    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class SnowflakeKeptGrantsE2ETestCase:
    description: str
    grant_sql: tuple[str, ...]
    expected_grants: tuple[str, ...]


@dataclass(frozen=True)
class SnowflakeDecimalWideningE2ETestCase:
    """An incremental number built from one value, then from one needing more room."""

    description: str
    first_value: str
    second_value: str
    expected_column: tuple[object, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_grants: tuple[str, ...]
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class SnowflakeWideningGovernanceE2ETestCase:
    """Policies or tags set between two builds, and whether a scale widening may rebuild."""

    description: str
    setup_sql: tuple[str, ...]
    expected_return_code: int
    expected_fragments: tuple[str, ...]
    expected_column: tuple[object, ...]


@dataclass(frozen=True)
class SnowflakeQuotedMergeE2ETestCase:
    description: str
    model: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class TextWideningE2ETestCase:
    """An incremental text column whose next delta has another length or kind of text."""

    description: str
    first_type: str
    second_type: str
    expected_return_code: int
    expected_fragment: str
    expected_type_kept: bool
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SnowflakeQuotedModelNamesE2ETestCase:
    """Models with quoted names, built, given a new source row, built again and fully refreshed."""

    description: str
    models: dict[str, str]
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]


@dataclass(frozen=True)
class NativeArrayLoadE2ETestCase:
    """A loader's Arrow column loaded into a managed source column declared native("ARRAY")."""

    description: str
    arrow_column: str
    expected_return_code: int
    expected_fragment: str
    rows_sql: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class FloatArrayLoadE2ETestCase:
    """A loader's float list loaded into a managed source column declared array(float)."""

    description: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnowflakeCursorColumnE2ETestCase:
    """One cursor column type, loaded incrementally at every grain, then given a newer row."""

    description: str
    column_type: str
    # The first build's source rows, then the row added before the second build, as SQL values.
    rows: tuple[str, ...]
    later_row: str
    expected_first_ids: tuple[int, ...]
    expected_later_ids: tuple[int, ...]
