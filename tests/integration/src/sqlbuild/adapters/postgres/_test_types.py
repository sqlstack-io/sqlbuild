from dataclasses import dataclass, field

from sqlbuild.adapter.contract.models import (
    ColumnInfo,
    CursorValue,
    QueryResult,
    RowDiffResult,
    RowDiffSampleRow,
    RowDiffTolerances,
    SchemaDiffResult,
)
from sqlbuild.adapter.contract.types import TablePromotionMode


@dataclass(frozen=True)
class PostgresSchemaIntrospectionTestCase:
    description: str
    table_name: str
    ddl: str
    expected_columns: tuple[ColumnInfo, ...]


@dataclass(frozen=True)
class PostgresQueryTestCase:
    description: str
    sql: str
    expected_result: QueryResult


@dataclass(frozen=True)
class PostgresBuildFlowTestCase:
    description: str
    table_name: str
    source_sql: str
    expected_row_count: int


@dataclass(frozen=True)
class PostgresMergeTestCase:
    description: str
    table_name: str
    initial_sql: str
    merge_sql: str
    unique_key: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresFailedMergeTestCase:
    description: str
    initial_sql: str
    # A delta whose matched rows update cleanly and whose new rows break the target's constraint,
    # so the INSERT fails after the UPDATE has run.
    merge_sql: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresDeleteInsertTestCase:
    description: str
    initial_sql: str
    delete_insert_sql: str
    unique_key: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresRowDiffTestCase:
    description: str
    left_sql: str
    right_sql: str
    unique_key: tuple[str, ...]
    expected_result: RowDiffResult
    excluded_columns: tuple[str, ...] = field(default_factory=tuple)
    tolerances: RowDiffTolerances | None = None
    cursor_column: str | None = None
    start_cursor: CursorValue | None = None
    end_cursor: CursorValue | None = None


@dataclass(frozen=True)
class PostgresRowDiffErrorTestCase:
    description: str
    left_sql: str
    right_sql: str
    unique_key: tuple[str, ...]
    expected_error_fragment: str
    tolerances: RowDiffTolerances | None = None


@dataclass(frozen=True)
class PostgresRowDiffSampleTestCase:
    description: str
    left_sql: str
    right_sql: str
    unique_key: tuple[str, ...]
    expected_unequal_rows: tuple[RowDiffSampleRow, ...] = field(default_factory=tuple)
    expected_side_only_rows: tuple[tuple[tuple[str, object], ...], ...] = field(
        default_factory=tuple
    )
    side: str = "left"


@dataclass(frozen=True)
class PostgresSchemaDiffTestCase:
    description: str
    left_ddl: str
    right_ddl: str
    expected_result: SchemaDiffResult


@dataclass(frozen=True)
class PostgresSeedTestCase:
    description: str
    csv_text: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresLoadSessionTestCase:
    description: str
    files: tuple[tuple[str, str], ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PostgresLoadBuildTestCase:
    """Postgres tables a load includes by pattern, and the rows the models built on them read."""

    description: str
    tables: tuple[tuple[str, tuple[tuple[int, str], ...]], ...]
    expected_orders: tuple[tuple[int, str], ...]
    expected_customers: tuple[tuple[int, str], ...]
    expected_loaded: tuple[str, ...]


@dataclass(frozen=True)
class PostgresTableFailureTestCase:
    """A load whose customers table fails while its orders table loads, the build's flags, and
    which models the build leaves in the warehouse."""

    description: str
    args: tuple[str, ...]
    expected_models: tuple[str, ...]


@dataclass(frozen=True)
class PostgresRebuiltRowsTestCase:
    description: str
    setup_sql: tuple[str, ...]
    model_sql: str
    promotion_mode: TablePromotionMode
    declared_columns: tuple[tuple[str, str], ...]
    expected_table_rows: int | None


@dataclass(frozen=True)
class PostgresAliasCaseTestCase:
    """A model's materialization and alias, a table created first, and the tables left after."""

    description: str
    materialization: str
    alias: str
    expected_table: str
    existing_tables: tuple[str, ...] = ()


@dataclass(frozen=True)
class RunStatementsCancelTestCase:
    """A statement long enough to find and cancel while its run runs, and how that ends."""

    description: str
    sql: str
    expected_confirmed: bool = True
    expected_cancelled_any: bool = True
    expected_statement_failed: bool = True
    expected_within_seconds: float = 60.0


@dataclass(frozen=True)
class ConcurrentStateTableTestCase:
    description: str
    connections: int
    rounds: int
    expected_failures: tuple[str, ...]


@dataclass(frozen=True)
class AwkwardStateSchemaTestCase:
    description: str
    schema: str
    expected_every_table_created: bool = True


@dataclass(frozen=True)
class CachedStateDdlTestCase:
    description: str
    schema: str
    expected_invalidating_statements: tuple[str, ...]


@dataclass(frozen=True)
class HeldCreateLockTestCase:
    description: str
    held_key: str
    expected_state_ddl_waits: bool
    expected_model_ddl_waits: bool
