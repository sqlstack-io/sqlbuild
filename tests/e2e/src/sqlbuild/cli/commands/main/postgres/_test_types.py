from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ChangedFailedBuildOutcome,
    ChangedInFlightOutcome,
)


@dataclass(frozen=True)
class PostgresBuildE2ETestCase:
    description: str
    expected_row_count: int
    expected_table_name: str = "fact_orders"
    command: tuple[str, ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresNodeResultE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresSourceLoaderStrategiesE2ETestCase:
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
class PostgresSourceLoaderDagE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresIntermediateDagStrategyE2ETestCase:
    description: str
    loader_py: str
    expected_intermediate_rows: tuple[tuple[object, ...], ...]
    expected_terminal_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "load", "--select", "+raw_events")
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresLoaderWaffleShopE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_event_count: int
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresSnapshotE2ETestCase:
    description: str
    expected_current_rows_after_initial_build: tuple[tuple[object, ...], ...]
    expected_current_rows_after_recovery: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]
    expected_failure_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PostgresSnapshotLeftoverRebuildE2ETestCase:
    """A first snapshot full refresh whose final audit fails, refreshed again, then fixed."""

    description: str
    expected_failure_fragment: str
    expected_rows_after_recovery: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresSnapshotApplyE2ETestCase:
    description: str
    expected_current_check_rows: tuple[tuple[object, ...], ...]
    expected_current_delete_rows: tuple[tuple[object, ...], ...]
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...]
    expected_historical_check_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresSourceDeferralE2ETestCase:
    description: str
    expected_model_rows: tuple[tuple[object, ...], ...]
    expected_loader_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "build", "--select", "stg_orders")
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresPartialSourceTypeEnforcementE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    command: tuple[str, ...] = ("--no-color", "build", "--select", "stg_orders")
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresDbtProfileE2ETestCase:
    description: str
    expected_toml_fragments: tuple[str, ...]
    unexpected_toml_fragments: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_rerun_fragments: tuple[str, ...]
    expected_plain_selector_block_fragments: tuple[str, ...]
    expected_return_code: int = 0


@dataclass(frozen=True)
class PostgresDbtSeedChangeE2ETestCase:
    description: str
    expected_initial_total: int
    expected_changed_total: int
    expected_changed_fragments: tuple[str, ...]
    expected_rerun_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PostgresModelMigrationE2ETestCase:
    description: str
    expected_destination_ids: tuple[tuple[object, ...], ...]
    expected_view_ids: tuple[tuple[object, ...], ...]
    expected_archive_ids: tuple[tuple[object, ...], ...]
    expected_view_options: tuple[tuple[object, ...], ...]
    expected_events: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresMigrationRollbackE2ETestCase:
    description: str
    expected_failure_fragment: str
    expected_destination_ids_after_failure: tuple[tuple[object, ...], ...]
    expected_previous_archives_after_failure: int
    expected_final_destination_ids: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresColumnMigrationE2ETestCase:
    description: str
    expected_columns: tuple[tuple[object, ...], ...]
    expected_amounts: tuple[tuple[object, ...], ...]
    expected_view_amounts: tuple[tuple[object, ...], ...]
    expected_events: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresColumnMigrationRollbackE2ETestCase:
    description: str
    expected_failure_fragment: str
    expected_columns_after_failure: tuple[tuple[object, ...], ...]
    expected_final_columns: tuple[tuple[object, ...], ...]
    expected_events: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresOldNameViewE2ETestCase:
    description: str
    materialized: str
    expected_old_name_kind: str
    expected_ids_after_rebuild: tuple[tuple[object, ...], ...]
    expected_warning_fragment: str
    expected_external_ids: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresBoundViewCrashE2ETestCase:
    description: str
    materialized: str
    changed_columns: str
    install_failure: Callable[[pytest.MonkeyPatch], None]
    expected_crash_exit_code: int
    expected_view_ids_after_crash: tuple[tuple[object, ...], ...]
    expected_view_ids_after_retry: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresOldNameGrantsE2ETestCase:
    description: str
    reader_role: str
    expected_reader_ids: tuple[tuple[object, ...], ...]
    expected_grants: tuple[str, ...]
    expected_new_table_error: str
    expected_plan_fragment: str
    schema_prefix: str = "sqlbuild_old_name_grants"


@dataclass(frozen=True)
class PostgresOldNameRevokeE2ETestCase:
    description: str
    materialized: str
    rebuilt_columns: str
    revoked_role: str
    granted_role: str
    expected_revoked_error: str
    expected_granted_ids: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresOldNameJanitorE2ETestCase:
    description: str
    replacement_sql: str
    expected_janitor_fragment: str
    expected_old_name_kinds: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresDefaultPrivilegesE2ETestCase:
    description: str
    materialized: str
    rebuilt_columns: str
    role: str
    revoke_before_rebuild: bool
    expected_error: str


@dataclass(frozen=True)
class PostgresLongModelNameE2ETestCase:
    description: str
    model_name: str
    model_columns: str
    expected_exit_code: int
    expected_scenario_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PostgresTemporaryTestFunctionsE2ETestCase:
    """A `sqb test` of an edited function, with or without temporary function copies."""

    description: str
    connection_option: str
    expected_exit_code: int
    expected_stdout_fragment: str


@dataclass(frozen=True)
class PostgresNativeColumnTypesE2ETestCase:
    """Columns declared as Postgres types, a loader's rows, and the columns and rows it creates."""

    description: str
    columns: tuple[tuple[str, str], ...]
    rows: str
    expected_types: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresLoaderCursorBoundsE2ETestCase:
    """A full load of a DATE-cursor `delete_insert` loader into Postgres, then a load bounded by
    `bounds`: the loader's calls and the table's rows."""

    description: str
    bounds: tuple[str, ...]
    expected_calls: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresPreservedOwnTablesE2ETestCase:
    """A `preserve` target on Postgres and the schema SQLBuild's own tables must go to."""

    description: str
    loader_line_template: str
    expected_own_schema_template: str


@dataclass(frozen=True)
class PostgresPreservedOwnTablesPruneE2ETestCase:
    """A `preserve` target keeping cost history in its default schema, and what a janitor keeps."""

    description: str
    target_lines_template: str
    older_observation_sql_template: str
    expected_observations: int


@dataclass(frozen=True)
class PostgresChangedFailedBuildE2ETestCase:
    description: str
    expected_outcome: ChangedFailedBuildOutcome


@dataclass(frozen=True)
class PostgresChangedInFlightE2ETestCase:
    description: str
    expected_outcome: ChangedInFlightOutcome


@dataclass(frozen=True)
class PostgresSnapshotNextVersionE2ETestCase:
    """A snapshot whose first version starts away from the default, after a key changes."""

    description: str
    model: str
    expected_versions: tuple[object, ...]


@dataclass(frozen=True)
class PostgresSeedFileMockE2ETestCase:
    """A loaded seed whose CSV then changes, and the rate a unit test reading it expects."""

    description: str
    file_rate: str
    expected_rate: str
    expected_exit_code: int
    expected_text: str


@dataclass(frozen=True)
class PostgresLoaderConnectionE2ETestCase:
    description: str
    loader_connection: str
    loader_keys: str = ""
    loader_setup: str = ""
    admin_setup: str = ""
    expected_owner_roles: dict[tuple[int, str], int] = field(default_factory=dict)
    expected_rows: tuple[tuple[object, ...], ...] = ()
    expected_fragments: tuple[str, ...] = ()
    build_args: tuple[str, ...] = ()


@dataclass(frozen=True)
class PostgresLoadTableE2ETestCase:
    """A `load:` built twice into a Postgres table a reader's view and grant depend on."""

    description: str
    setup: str
    first_rows: str
    second_rows: str
    write_strategy: str
    build_args: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresWarehouseCommentsE2ETestCase:
    """An incremental model's edited description, and the comments after each build."""

    description: str
    edited_description: str
    expected_created: dict[str, object]
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class PostgresKeptGrantsE2ETestCase:
    """Access set up on a built table, the rebuild, and the access the rebuilt table has."""

    description: str
    materialized: str
    grant_sql: tuple[str, ...]
    rebuild_command: tuple[str, ...]
    expected_owner: str
    expected_grants: tuple[str, ...]
    rebuilt_columns: str = "order_id, order_date, amount_cents"
    extra_config: str = ""
    schema_prefix: str = "sqlbuild_kept_grants"


@dataclass(frozen=True)
class PostgresMigrationKeptGrantsE2ETestCase:
    """Access set up on a table a forced migration then replaces, and the access it keeps."""

    description: str
    materialized: str
    grant_sql: tuple[str, ...]
    expected_owner: str
    expected_grants: tuple[str, ...]
    expected_reader_rows: tuple[tuple[object, ...], ...]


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
class PostgresDeclaredNameTestCase:
    description: str
    contract: str
    columns: str
    select: str
    expected_nullable: tuple[tuple[str, bool], ...]


@dataclass(frozen=True)
class PostgresMixedCaseSchemaE2ETestCase:
    """A model built twice in a target schema whose configured name has capitals."""

    description: str
    materialized: str
    rebuilt_columns: str
    expected_rows: tuple[tuple[object, ...], ...]
    schema_prefix: str = "SqlbuildMixedCase"
    # Objects created first in a quoted schema of the configured name, which SQLBuild never uses.
    quoted_schema_objects: str = ""


@dataclass(frozen=True)
class PostgresReservedWordModelsE2ETestCase:
    """Models named after reserved words, built, given a new source row and built again."""

    description: str
    models: dict[str, str]
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]


@dataclass(frozen=True)
class PostgresRoleOwnerE2ETestCase:
    description: str
    # Keys added to the login's connection, such as its `role`.
    connection_keys: dict[str, object]
    expected_owner: str


@dataclass(frozen=True)
class PostgresRoleCaseE2ETestCase:
    description: str
    role: str
    expected_error: tuple[str, str]


@dataclass(frozen=True)
class PostgresRoleCancelE2ETestCase:
    description: str
    connection_keys: dict[str, object]
    # Run as the admin before cancelling, such as a login default for the role.
    login_setup_sql: str
    expected_outcome: tuple[bool, int, tuple[str, ...]]


@dataclass(frozen=True)
class PostgresSinkE2ETestCase:
    """Builds of a DuckDB model whose sink delivers into Postgres, and what the last one leaves."""

    description: str
    sink_entry: str
    builds: tuple[tuple[str, ...], ...]
    expected_exit_codes: tuple[int, ...]
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresWidenedSinkE2ETestCase:
    """A Postgres sink built again after its model gained a column, and what that leaves."""

    description: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresExportedSinkE2ETestCase:
    """A sink delivering into a table an exporter made that a BI role reads, and what it leaves."""

    description: str
    sink_entry: str
    expected_rows: tuple[tuple[object, ...], ...]
    # The exporter's `order_id` column; a merge upserts on a unique index over it.
    order_id_column: str = "order_id INTEGER"
    # The build's arguments after `sqb`.
    command: tuple[str, ...] = ("build",)


class PostgresExportedDelivery(NamedTuple):
    """What a build delivering into an exporter-made table leaves."""

    output: str
    exit_code: int
    rows: tuple[tuple[object, ...], ...]
    metadata_columns: tuple[tuple[object, ...], ...]
    # Whether the BI role can still read the table, and whether it is still the exporter's table.
    bi_reads: bool
    same_table: bool


@dataclass(frozen=True)
class PostgresSinkPrivilegeE2ETestCase:
    """A sink built once as the admin, then run through a role with only `grants` on its table."""

    description: str
    grants: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresSinkGrantE2ETestCase:
    """A sink built once as the admin, then rebuilt with new rows through a role with `grants`."""

    description: str
    sink_entry: str
    grant_statement: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresSinkPlanJsonE2ETestCase:
    """A sink built once as the admin, then planned as JSON through a role with `grants`."""

    description: str
    grants: str
    command: tuple[str, ...]
    expected_warning: tuple[str, str, str, str]


class InterruptedLockedBuild(NamedTuple):
    """A `sqb build` sent SIGINT while a statement of it waited on another session's lock."""

    sigint_ignored: bool
    returncode: int
    stop_seconds: float
    output: str


@dataclass(frozen=True)
class LockedLoadInterruptE2ETestCase:
    """A build whose SQLLoad run waits on a locked Postgres table, and what a Ctrl+C leaves."""

    description: str
    prepare: Callable[..., Path]
    release_after_seconds: float
    # What the build left: the sink table's row count, or the load's tables in DuckDB.
    left: Callable[..., object]
    expected_left: object


@dataclass(frozen=True)
class PostgresSeedColumnNamesE2ETestCase:
    """A Postgres seed whose headers need quoting, and the rows a model reads back from it."""

    description: str
    expected_rows: tuple[tuple[object, ...], ...]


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
class PostgresRebuiltTableViewsE2ETestCase:
    """A model with views over it, rebuilt twice after its source gains a row."""

    description: str
    model_sql: str
    rebuild_command: tuple[str, ...]
    expected_ids: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresOldNameViewColumnChangeE2ETestCase:
    """A renamed table model rebuilt with changed columns under its compatibility view."""

    description: str
    columns: str
    expected_view_columns: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresPreviousTableViewE2ETestCase:
    """A view left reading the moved-aside table when a full refresh runs again."""

    description: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PostgresCaseCollisionE2ETestCase:
    """Models whose table names differ only in case in one schema, and the compile refusal."""

    description: str
    models: dict[str, str]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PostgresOffsetCursorStartE2ETestCase:
    """Two builds of the offset cursor_start edge case on Postgres and each model's event IDs."""

    description: str
    expected_ids: dict[str, tuple[int, ...]]
