from dataclasses import dataclass, field


@dataclass(frozen=True)
class BigQueryCliTestCase:
    description: str
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryDbtProfileE2ETestCase:
    description: str
    schema_prefix: str
    expected_toml_fragments: tuple[str, ...]


@dataclass(frozen=True)
class BigQueryNodeResultE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryBuildE2ETestCase:
    description: str
    expected_table_name: str
    expected_row_count: int
    expected_fact_order_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_udf_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_python_udf_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_daily_revenue_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    command: tuple[str, ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQuerySourceLoaderStrategiesE2ETestCase:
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
class BigQuerySourceLoaderSchemaEvolutionE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryIntermediateDagStrategyE2ETestCase:
    description: str
    loader_py: str
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "load", "--select", "+raw_events")
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryDiffE2ETestCase:
    description: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryCloneE2ETestCase:
    description: str
    default_command: tuple[str, ...]
    hard_copy_command: tuple[str, ...]
    expected_default_stdout_fragments: tuple[str, ...]
    expected_hard_copy_stdout_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class BigQueryModelBuildE2ETestCase:
    description: str
    model_name: str
    expected_sql_fragment: str
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryErrorE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_error_fragment: str
    expected_return_code: int = 1


@dataclass(frozen=True)
class BigQueryScenarioRemoteE2ETestCase:
    description: str
    expected_stdout_fragments: tuple[str, ...]
    expected_retained_suffix_counts: dict[str, int]
    expected_row_counts_by_suffix: dict[str, int]


@dataclass(frozen=True)
class BigQuerySnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class BigQuerySnapshotApplyE2ETestCase:
    description: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class BigQuerySourceDeferralE2ETestCase:
    description: str
    expected_model_rows: tuple[tuple[object, ...], ...]
    expected_loader_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "build", "--select", "stg_orders")
    expected_return_code: int = 0


@dataclass(frozen=True)
class BigQueryLayoutChangeE2ETestCase:
    """A model's partitioning, the one it changes to, and what plan, catalog and rows show."""

    description: str
    first_partition_by: str
    changed_partition_by: str
    expected_first_layout: tuple[tuple[str, str, object], ...]
    expected_warning_codes: tuple[str, ...]
    expected_rebuilt_layout: tuple[tuple[str, str, object], ...]
    expected_kept_order_ids: tuple[int, ...]
    expected_rebuilt_order_ids: tuple[int, ...]
    promotion_mode: str = "staged"


@dataclass(frozen=True)
class BigQueryTableLayoutRebuildE2ETestCase:
    """A table model's partitioning and clustering, what they change to, and the rebuilt table."""

    description: str
    promotion_mode: str
    first_layout: tuple[str, str]
    changed_layout: tuple[str, str]
    expected_first_layout: tuple[tuple[str, str, object], ...]
    expected_rebuilt_layout: tuple[tuple[str, str, object], ...]
    expected_order_ids: tuple[int, ...]


@dataclass(frozen=True)
class BigQueryContractTypesE2ETestCase:
    """An enforced BigQuery contract whose declared types the catalog lists under other names."""

    description: str
    materialization: str
    declared_columns: str
    expected_return_code: int
    expected_output: str
    expected_downstream_tables: int


@dataclass(frozen=True)
class BigQueryViewContractE2ETestCase:
    """An enforced contract on a BigQuery view, and what the build reports and creates after it."""

    description: str
    declared_columns: str
    expected_return_code: int
    expected_output: str
    expected_downstream_tables: int


@dataclass(frozen=True)
class BigQueryCursorReadE2ETestCase:
    """Cursor incrementals over a source and over a view, built twice, and the rows they hold."""

    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_absent_fragments: tuple[str, ...]


@dataclass(frozen=True)
class BigQueryDateSnapshotE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class BigQueryDateSnapshotValidityE2ETestCase:
    """A DATE `updated_at` snapshot whose strategy or first valid-from is not the default."""

    description: str
    strategy_lines: str
    snapshot_config: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class BigQueryDeclaredKeysE2ETestCase:
    description: str
    first_keys: str
    changed_keys: str
    expected_warning_codes: tuple[str, ...]
    expected_audit_only_keys: str
    expected_first_order_keys: tuple[
        tuple[str, ...], tuple[tuple[tuple[str, ...], str, tuple[str, ...]], ...]
    ]
    expected_changed_order_keys: tuple[
        tuple[str, ...], tuple[tuple[tuple[str, ...], str, tuple[str, ...]], ...]
    ]
    expected_customer_primary_key: tuple[str, ...]
    expected_order_ids: tuple[int, ...]


@dataclass(frozen=True)
class BigQueryWarehouseCommentsE2ETestCase:
    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class BigQueryKeptTableGrantsE2ETestCase:
    """A build that replaces a table whose own IAM policy binds a role, and the models it runs."""

    description: str
    promotion_mode: str
    first_models: dict[str, str]
    changed_models: dict[str, str]
    removed_models: tuple[str, ...]
    table: str
    expected_min_order_id: int


@dataclass(frozen=True)
class BigQueryRefusedAliasE2ETestCase:
    """A model alias BigQuery reads as a string, and what compile reports for it."""

    description: str
    alias: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class BigQueryQuotedAliasE2ETestCase:
    """Model aliases in backticks, and the tables and rows two builds and a full refresh leave."""

    description: str
    aliases: dict[str, str]
    expected_tables: tuple[tuple[str], ...]
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]
