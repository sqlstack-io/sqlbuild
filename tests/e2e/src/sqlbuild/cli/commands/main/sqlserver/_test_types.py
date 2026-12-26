from dataclasses import dataclass, field


@dataclass(frozen=True)
class SqlServerBuildE2ETestCase:
    description: str
    expected_row_count: int
    expected_table_name: str = "fact_orders"
    command: tuple[str, ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class SqlServerDiffE2ETestCase:
    description: str
    command: tuple[str, ...]
    mutation_sql: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...]
    expected_return_code: int
    expected_absent_stdout_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class SqlServerDbtProfileE2ETestCase:
    description: str
    schema_prefix: str
    expected_toml_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SqlServerNodeResultE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class SqlServerSnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SqlServerSnapshotApplyE2ETestCase:
    description: str
    database_collation: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerLoaderRefusalE2ETestCase:
    description: str
    expected_fragment: str


@dataclass(frozen=True)
class SqlServerTableIndexE2ETestCase:
    description: str
    rerun_sql: str
    expected_indexes: tuple[tuple[str, str], ...]
    expected_rows_after_rerun: tuple[tuple[str, int, str], ...]


@dataclass(frozen=True)
class SqlServerColumnstoreRefusalE2ETestCase:
    description: str
    expected_failure_fragments: tuple[str, ...]
    expected_index_after_heap: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class SqlServerMigratedIndexE2ETestCase:
    description: str
    expected_indexes: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class SqlServerSnapshotIndexChangeE2ETestCase:
    description: str
    expected_plan_codes: tuple[str, ...]
    expected_full_refresh_codes: tuple[str, ...]


@dataclass(frozen=True)
class SqlServerKeptGrantsE2ETestCase:
    """Access set up on a built table, the rebuild, and the access the rebuilt table has."""

    description: str
    grant_sql: tuple[str, ...]
    rebuild_command: tuple[str, ...]
    expected_owner: str
    expected_grants: tuple[str, ...]
    rebuilt_columns: str = "order_id, amount_cents, status"
    extra_config: str = ""


@dataclass(frozen=True)
class SqlServerTargetDatabaseE2ETestCase:
    description: str
    builds: tuple[tuple[int, str, str, str, str], ...]
    expected_old_name_rows: tuple[tuple[object, ...], ...]
    expected_views: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerDecimalWideningE2ETestCase:
    """An incremental decimal built from one value, then from another that may need more room."""

    description: str
    on_schema_change: str
    first_value: str
    second_value: str
    expected_exit_code: int
    expected_column: tuple[object, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_fragment: str = ""
    # Extra MODEL settings, such as `, sqlserver (index 'heap')`; none keeps columnstore tables.
    model_settings: str = ""
    # Statements run on the table between the builds; `{table}` names it and `{schema}` its schema.
    table_setup_sql: tuple[str, ...] = ()
    # Statements run before the schema is dropped, each allowed to fail.
    cleanup_sql: tuple[str, ...] = ()


@dataclass(frozen=True)
class DeclaredNullabilityTestCase:
    description: str
    materialized: str
    contract: str
    builds: tuple[tuple[str, str], ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_nullable: tuple[tuple[str, bool], ...]


@dataclass(frozen=True)
class SqlServerDeclaredColumnTestCase:
    description: str
    columns: str
    select: str
    expected_columns: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerBareTextSeedE2ETestCase:
    description: str
    column_type: str
    expected_type: tuple[str, int]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerBareTextModelE2ETestCase:
    description: str
    config: str
    column_type: str
    select_sql: str
    stored_type_sql: str
    expected_types: tuple[tuple[str, int], ...]
    expected_rows: tuple[tuple[object, ...], ...]
    # Schema finding kinds a plan after the builds reports; a sized declaration still reads as
    # changed, since the catalog lists no lengths.
    expected_plan_findings: tuple[str, ...] = ()
    expected_second_return_code: int = 0


@dataclass(frozen=True)
class SqlServerMigrationKeptGrantsE2ETestCase:
    """Access set up on a built table, then a migration that replaces it, and the access left."""

    description: str
    grant_sql: tuple[str, ...]
    expected_owner: str
    expected_grants: tuple[str, ...]


@dataclass(frozen=True)
class RepeatedUniqueKeyTestCase:
    """Two builds of an incremental model whose later rows repeat a unique_key."""

    description: str
    strategy: str
    initial_rows: str
    loaded_rows: str
    second_command: tuple[str, ...]
    expected_second_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerSnapshotStringTypeE2ETestCase:
    """A snapshot whose string column comes back under another string type."""

    description: str
    first_type: str
    second_type: str
    expected_return_code: int
    expected_fragment: str


@dataclass(frozen=True)
class TextWideningE2ETestCase:
    """An incremental text column whose next delta has another length or kind of text."""

    description: str
    first_type: str
    second_type: str
    second_tier: str
    second_declaration: str
    expected_return_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SqlServerDeclaredLengthE2ETestCase:
    """A table model column declared with a text type its produced text may not fit."""

    description: str
    column_type: str
    source_type: str
    tier: str
    expected_return_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SqlServerIgnoredMicrobatchTextE2ETestCase:
    """An ignoring microbatch whose later batch holds text the stored column would change."""

    description: str
    later_rows: str
    expected_fragment: str
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SqlServerSourceTextE2ETestCase:
    """A source column declared as a text type its stored text may not fit."""

    description: str
    stored_type: str
    declared_type: str
    tier: str
    expected_return_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SqlServerRecodedTextE2ETestCase:
    """A model whose existing target column stores text in another code page than its delta."""

    description: str
    model: str
    later_tier: str
    expected_return_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class SqlServerDeclaredSeedE2ETestCase:
    """A seed column declared with a text type its CSV text may not fit."""

    description: str
    csv: str
    expected_return_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlServerReservedWordModelsE2ETestCase:
    """The reserved-word edge-case project, built twice on SQL Server."""

    description: str
    # Bracketed relation name and its rows after the second build.
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]
    # Each view's MS_Description after the second build.
    expected_view_descriptions: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class SqlServerQuotedModelNamesE2ETestCase:
    """The quoted model names edge case, built, given a new order, rebuilt and fully refreshed."""

    description: str
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]
