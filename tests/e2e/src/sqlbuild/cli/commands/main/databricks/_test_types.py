from dataclasses import dataclass, field


@dataclass(frozen=True)
class DatabricksCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class DatabricksDbtProfileE2ETestCase:
    description: str
    schema_prefix: str
    expected_toml_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DatabricksNodeResultE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class DatabricksBuildE2ETestCase:
    description: str
    expected_table_name: str
    expected_row_count: int
    expected_fact_order_rows: tuple[tuple[object, ...], ...]
    expected_udf_rows: tuple[tuple[object, ...], ...]
    expected_daily_revenue_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class DatabricksSourceLoaderStrategiesE2ETestCase:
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
class DatabricksIntermediateDagStrategyE2ETestCase:
    description: str
    loader_py: str
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "load", "--select", "+raw_events")
    expected_return_code: int = 0


@dataclass(frozen=True)
class DatabricksDiffE2ETestCase:
    description: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class DatabricksCloneE2ETestCase:
    description: str
    default_command: tuple[str, ...]
    hard_copy_command: tuple[str, ...]
    expected_default_stdout_fragments: tuple[str, ...]
    expected_hard_copy_stdout_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DatabricksErrorE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_error_fragment: str
    expected_return_code: int = 1


@dataclass(frozen=True)
class DatabricksScenarioRemoteE2ETestCase:
    description: str
    expected_stdout_fragments: tuple[str, ...]
    expected_retained_suffix_counts: dict[str, int]
    expected_row_counts_by_suffix: dict[str, int]


@dataclass(frozen=True)
class DatabricksSnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DatabricksSnapshotApplyE2ETestCase:
    description: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DatabricksLayoutChangeE2ETestCase:
    """A model's clustering columns, the ones it changes to, and what plan, table and rows show."""

    description: str
    first_cluster_by: str
    changed_cluster_by: str
    expected_first_layout: tuple[tuple[str, ...], str]
    expected_warning_codes: tuple[str, ...]
    expected_rebuilt_layout: tuple[tuple[str, ...], str]
    expected_kept_order_ids: tuple[int, ...]
    expected_rebuilt_order_ids: tuple[int, ...]


@dataclass(frozen=True)
class DatabricksWarehouseCommentsE2ETestCase:
    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class DatabricksDecimalWideningE2ETestCase:
    """An incremental decimal built, granted, then built from a value needing more room."""

    description: str
    table_setup_sql: tuple[str, ...]
    expected_type: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_type_widening: str
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class DatabricksMigrationKeptGrantsE2ETestCase:
    """A granted table that a forced model migration replaces from a renamed-in stage."""

    description: str
    # Statements run on the built table before the migration; {table} is its name.
    grant_sql: tuple[str, ...]
    expected_owner: str
    expected_grants: frozenset[tuple[str, str]]


@dataclass(frozen=True)
class DatabricksWideningGovernanceE2ETestCase:
    """A model layout, settings made between two builds, and whether a widening may rebuild."""

    description: str
    layout: str
    setup_sql: tuple[str, ...]
    expected_return_code: int
    expected_fragments: tuple[str, ...]
    expected_type: str
    expected_tags: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DatabricksRefusedAliasE2ETestCase:
    """A model alias Databricks cannot hold as a table name, and what compile reports for it."""

    description: str
    alias: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DatabricksQuotedAliasE2ETestCase:
    """Model aliases in backticks, and the tables and rows two builds and a full refresh leave."""

    description: str
    aliases: dict[str, str]
    expected_tables: tuple[tuple[str], ...]
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]
