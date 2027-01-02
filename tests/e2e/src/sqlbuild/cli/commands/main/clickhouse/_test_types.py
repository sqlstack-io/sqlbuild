from dataclasses import dataclass, field

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RecallDeliveryTestCase,
)


@dataclass(frozen=True)
class ClickHouseBuildE2ETestCase:
    description: str
    expected_customer_rows: tuple[tuple[object, ...], ...]
    expected_order_totals: tuple[tuple[object, ...], ...]
    expected_name_rows: tuple[tuple[object, ...], ...]
    expected_daily_rows_after_first_build: tuple[tuple[object, ...], ...]
    expected_daily_rows_after_second_build: tuple[tuple[object, ...], ...]
    expected_latest_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseSnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseSnapshotApplyE2ETestCase:
    description: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseDiffE2ETestCase:
    description: str
    command: tuple[str, ...]
    mutation_sql: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...]
    expected_return_code: int
    expected_absent_stdout_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class ClickHouseCloneE2ETestCase:
    description: str
    expected_stdout_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHousePhysicalLayoutE2ETestCase:
    description: str
    first_events: str
    later_events: str
    expected_create_fragments: tuple[str, ...]
    expected_primary_key_columns: tuple[str, ...]
    expected_partition_rewrites: dict[str, bool]
    expected_totals: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseLayoutChangeE2ETestCase:
    description: str
    first_partition_by: str
    changed_partition_by: str
    full_refresh_args: tuple[str, ...]
    expected_warning_codes: tuple[str, ...]
    expected_full_refresh_warning_codes: tuple[str, ...]
    expected_rebuilt_fragment: str


@dataclass(frozen=True)
class ClickHouseNullabilityE2ETestCase:
    description: str
    model_sql: str
    edited_select: str
    expected_return_code: int
    expected_output_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_types: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseWaffleShopE2ETestCase:
    description: str
    expected_return_codes: tuple[int, int, int]
    expected_summary_fragments: tuple[str, str, str]
    expected_row_counts: dict[str, int]
    replanned_model: str
    expected_replan: tuple[str, int]


@dataclass(frozen=True)
class ClickHouseOutputColumnNameE2ETestCase:
    description: str
    selected_order_id: str
    expected_return_code: int
    expected_output_fragments: tuple[str, ...]
    expected_columns: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallRetentionTestCase:
    description: str
    recall_settings: str
    expected_ttl_days: tuple[tuple[str, int], ...]


@dataclass(frozen=True)
class ClickHouseRecallExpiryTestCase:
    description: str
    created_with: str
    recall_settings: str
    aged_days: int
    expected_fix_statements: int


@dataclass(frozen=True)
class ClickHouseRecallDuplicateTestCase:
    description: str
    view_counts_sql: str
    expected_physical_factor: int


@dataclass(frozen=True)
class ClickHouseRecallPermissionTestCase:
    description: str
    connection_settings: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseRecallConcurrencyTestCase:
    description: str
    targets: tuple[str, ...]
    expected_status: str


@dataclass(frozen=True)
class ClickHouseRecallAbandonedTestCase:
    description: str
    heartbeat_seconds: str
    expected_status: str


@dataclass(frozen=True)
class ClickHouseRecallOutputTestCase:
    description: str
    args: tuple[str, ...]
    expected_stream: str


@dataclass(frozen=True)
class ClickHouseRecallRetentionConflictTestCase:
    description: str
    created_with: str
    built_with: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseRecallLimitedWriterTestCase:
    description: str
    between_builds: tuple[str, ...]
    expected_recorded: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallPartialInsertTestCase:
    description: str
    revoked_inserts: tuple[str, ...]
    expected_delivery: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallArtifactAgeTestCase:
    description: str
    artifact_age_days: int
    reference_age_days: int
    expected_availability: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallQueryOutputSinkTestCase:
    description: str
    sql: str
    expected_fragment: str


@dataclass(frozen=True)
class ClickHouseRecallFirstReleaseStoreTestCase:
    description: str
    expected_recorded: list[list[object]]
    expected_notice: str
    expected_heartbeat_columns: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallUnlimitedOutputTestCase:
    description: str
    thread_lines: str
    expected_minimum_bytes: int


@dataclass(frozen=True)
class ClickHouseRecallBehindStoreTestCase:
    description: str
    expected_notice: str
    expected_ddl_fragments: tuple[str, ...]
    expected_recorded: list[list[object]]
    expected_heartbeat_columns: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallPushdownTestCase:
    description: str
    sql: str
    expected_rows: list[list[object]]
    max_read_fraction: float


@dataclass(frozen=True)
class ClickHouseRecallExpiredVersionTestCase:
    description: str
    stale_view: str
    expected_statement_columns: tuple[tuple[object, ...], ...]
    expected_version: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallUnknownRelationTestCase:
    description: str
    sql: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseRecallNewerStoreTestCase:
    description: str
    newer_view: str
    expected_future_columns: tuple[tuple[object, ...], ...]
    expected_version_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallVersionRefreshTestCase:
    description: str
    row_age_days: int
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallUnrecordedBehindTestCase:
    description: str
    stale_view: str
    expected_notice: str
    expected_version_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallReadOnlyUserTestCase:
    description: str
    view_names: tuple[str, ...]
    expected_status: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallViewEquivalenceTestCase:
    description: str
    replaced_views: tuple[str, ...]
    all_views: tuple[str, ...]
    expected_statuses: list[list[object]]
    expected_added_columns: tuple[tuple[tuple[object, ...], ...], ...]
    expected_dictionary_encoded_columns: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class ClickHouseRecallTableReadsTestCase:
    description: str
    view: str
    expected_tables: tuple[str, ...]
    expected_primary_key_reads: int


@dataclass(frozen=True)
class ClickHouseRecallPreviousVersionTestCase:
    description: str
    replaced_views: tuple[str, ...]
    expected_notice: str
    expected_ddl_fragments: tuple[str, ...]
    expected_version: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallRefusedSettingTestCase:
    description: str
    user_settings: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseRecallReaderSettingsTestCase:
    description: str
    user_settings: str
    expected_rows: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallDatabaseCreationTestCase:
    description: str
    writer_privileges: str
    expected_notice: str
    expected_invocations: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallExistingDatabaseTestCase:
    description: str
    expected_database_creations: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallMissingDatabaseTestCase:
    description: str
    writer_privileges: str
    expected_fragments: tuple[str, ...]
    expected_databases: tuple[tuple[object, ...], ...]
    expected_invocations: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallStaleViewsTestCase:
    description: str
    deleted_version_rows: str
    writer_privileges: str
    expected_notices: int
    expected_stale_views: tuple[tuple[object, ...], ...]
    expected_version: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallExternalContextTestCase:
    description: str
    external_context: str
    sql: str
    expected_rows: list[list[object]]


@dataclass(frozen=True)
class ClickHouseRecallRefusedTablesTestCase:
    description: str
    writer_privileges: str
    expected_fragments: tuple[str, ...]
    expected_databases: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallDocumentedGrantsTestCase:
    description: str
    writer_privileges: str
    dropped_column: tuple[str, str]
    expected_columns: tuple[tuple[object, ...], ...]
    expected_stale_views: tuple[tuple[object, ...], ...]
    expected_version: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseJanitorUsageE2ETestCase:
    description: str
    janitor_command: tuple[str, ...]
    expected_fragments: tuple[str, ...]
    unexpected_fragments: tuple[str, ...]
    expected_remaining: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseJanitorUsageUncheckedE2ETestCase:
    description: str
    connection_settings: str
    grants: tuple[str, ...]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseNativeColumnTypesE2ETestCase:
    """Columns declared as ClickHouse types, a loader's rows, and the columns and rows created."""

    description: str
    columns: tuple[tuple[str, str], ...]
    rows: str
    expected_types: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseMillisecondCursorLoaderE2ETestCase:
    """A `delete_insert` loader whose undeclared TIMESTAMP cursor loads into an exporter's
    `DateTime64(3)` column, under the project's `on_sub_millisecond`."""

    description: str
    microsecond: int
    project_settings: str
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseLoaderCursorBoundsE2ETestCase:
    """A TIMESTAMP-cursor `delete_insert` loader loaded into ClickHouse three times: in full,
    again from the table's own maximum, then bounded by `bounds`: its calls and the table's rows."""

    description: str
    bounds: tuple[str, ...]
    expected_calls: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRecallDeliveryTestCase(RecallDeliveryTestCase):
    description: str
    # Copies of each of the run's worker invocations in the ClickHouse store once delivery settles.
    expected_copies: int = 1


@dataclass(frozen=True)
class ClickHouseSnapshotFullRefreshE2ETestCase:
    """A snapshot full refresh promoted by swap, and the generations it leaves."""

    description: str
    expected_live_plans: tuple[tuple[object, ...], ...]
    expected_previous_plans: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseSeedFileMockE2ETestCase:
    """A unit test whose model reads a seed it doesn't mock, the seed's file, and the outcome."""

    description: str
    currencies_csv: str
    expected_rows: str
    expected_exit_code: int
    expected_text: str


@dataclass(frozen=True)
class ClickHouseWarehouseCommentsE2ETestCase:
    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class ClickHouseMarkerUpgradeE2ETestCase:
    description: str
    expected_partition_counts: tuple[tuple[object, ...], ...]
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class ClickHouseRecallWithoutEnvFileTestCase:
    description: str
    command: tuple[str, ...]
    expected_stdout_fragment: str


@dataclass(frozen=True)
class ClickHouseDecimalWideningE2ETestCase:
    """An appended decimal that needs more room, under a sorting key that may use it."""

    description: str
    order_by: str
    column_type: str
    widened_column_type: str
    widened_value: str
    expected_return_code: int
    expected_fragment: str
    expected_type: str
    expected_rows: tuple[tuple[str | None, ...], ...]


@dataclass(frozen=True)
class ClickHouseMicrobatchNullabilityE2ETestCase:
    description: str
    first_amount: str
    expected_types: tuple[tuple[str, str], ...]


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
class ClickHouseKeyNullabilityE2ETestCase:
    description: str
    materialized: str
    runs: int
    expected_types: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class ClickHouseLoadSettingClashE2ETestCase:
    description: str
    command: tuple[str, ...]
    loader_profile: str
    loader_settings: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ClickHouseLoadSettingsE2ETestCase:
    description: str
    loader_profile: str
    builder_profile: str
    builder_settings: str
    expected_load_settings: tuple[tuple[object, ...], ...]
    expected_model_settings: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseExportedSinkE2ETestCase:
    """A sink delivering into a ClickHouse table an exporter made, and what it leaves."""

    description: str
    write_strategy: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseTimesSinkE2ETestCase:
    """A replace sink into an exporter's ClickHouse table of `Date` and `DateTime64(3)` columns."""

    description: str
    seen_at: str
    expected_exit_code: int
    expected_rows: tuple[tuple[object, ...], ...]
    # The sink entry's own keys, after its write_strategy.
    entry_keys: str = ""
    # Project settings, as TOML lines under [settings].
    project_settings: str = ""
    expected_fragment: str = ""


@dataclass(frozen=True)
class ClickHouseDroppedColumnSinkE2ETestCase:
    """Two builds of a replace sink whose model's second build lacks a column the table holds."""

    description: str
    order_by: str
    expected_second_exit_code: int
    expected_columns: tuple[tuple[object, ...], ...]
    expected_fragment: str = ""


@dataclass(frozen=True)
class ClickHouseSinkE2ETestCase:
    """Builds of a DuckDB model whose sink delivers into ClickHouse, and the rows they leave."""

    description: str
    model_values: tuple[int, ...]
    builds: tuple[tuple[str, ...], ...]
    expected_exit_codes: tuple[int, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    # Under append, only a reload leaves the rebuilt rows alone.
    write_strategy: str = "replace"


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
class ClickHouseSnapshotStringTypeE2ETestCase:
    """A snapshot whose string column comes back under another string type."""

    description: str
    first_type: str
    second_type: str
    expected_return_code: int
    expected_fragment: str


@dataclass(frozen=True)
class ClickHouseSinkChangesPlanE2ETestCase:
    """`sqb plan` of a replace sink whose model lost a column its ClickHouse table holds."""

    description: str
    table_sql: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_json: dict[str, object]
    expected_codes: tuple[str, ...]
    # Connection keys over the test server's, such as a port nothing listens on.
    destination: dict[str, object] = field(default_factory=dict)
    expected_unchecked: bool = False
