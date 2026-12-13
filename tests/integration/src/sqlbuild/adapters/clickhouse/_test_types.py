from dataclasses import dataclass
from datetime import datetime

from sqlbuild.adapter.contract.models import ColumnInfo


@dataclass(frozen=True)
class ClickHouseQueryTestCase:
    description: str
    sql: str
    expected_columns: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseInspectionTestCase:
    description: str
    ddl: str
    expected_columns: tuple[ColumnInfo, ...]
    expected_relation_type: str


@dataclass(frozen=True)
class ClickHouseSeedTestCase:
    description: str
    csv_contents: str
    columns: tuple[ColumnInfo, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRewriteTestCase:
    description: str
    strategy: str
    partition_by: str
    initial_rows: tuple[tuple[int, str, int, str], ...]
    incoming_rows: tuple[tuple[int, str, int, str], ...]
    unique_key: tuple[str, ...] = ("order_id",)
    exclude_columns: tuple[str, ...] = ()
    window: tuple[str, str] | None = None
    expected_leftover_tables: tuple[tuple[object, ...], ...] = ()


@dataclass(frozen=True)
class ClickHouseRewriteFaultTestCase:
    description: str
    fail_statement_number: int
    expected_states_after_crash: tuple[tuple[tuple[object, ...], ...], ...]
    expected_rows_after_rerun: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseFunctionTestCase:
    description: str
    arguments: tuple[tuple[str, str], ...]
    returns: str
    body_sql: str
    call_sql: str
    expected_value: object


@dataclass(frozen=True)
class ClickHouseQualifiedNameTestCase:
    description: str
    database: str
    schema: str
    name: str
    expected_code: str


@dataclass(frozen=True)
class ClickHouseSwapTestCase:
    description: str
    target_sql: str
    staging_sql: str
    expected_view_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseStateTableTestCase:
    description: str
    expected_engines: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseConcurrentWindowTestCase:
    description: str
    day_count: int
    start_offsets: tuple[int, ...]
    window_days: int
    expected_error_count: int
    expected_summary: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseCloneTestCase:
    description: str
    partition_by: str
    expected_summary: tuple[tuple[object, ...], ...]
    expected_partition_key: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseRefusedFunctionTestCase:
    description: str
    body_sql: str
    expected_code: str


@dataclass(frozen=True)
class ClickHouseInterruptTestCase:
    description: str
    sql: str
    delay_seconds: float
    expected_outcome: tuple[bool, bool, int]
    expected_max_seconds: float


@dataclass(frozen=True)
class ClickHouseCursorFilterTestCase:
    description: str
    rows_sql: str
    start: str
    end: str
    expected_count: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseColumnMigrationTestCase:
    description: str
    added: tuple[ColumnInfo, ...]
    widened: tuple[ColumnInfo, ...]
    renamed: tuple[str, str]
    dropped: tuple[str, ...]
    expected_columns: tuple[ColumnInfo, ...]


@dataclass(frozen=True)
class ClickHouseStateTimestampTestCase:
    description: str
    created_at: datetime
    expected_created_at: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ClickHouseSchemaDiffTestCase:
    description: str
    left_ddl_columns: str
    right_ddl_columns: str
    expected_type_changes: tuple[tuple[str, str, str], ...]


@dataclass(frozen=True)
class ClickHouseRewriteCommentsTestCase:
    description: str
    incoming_rows: tuple[tuple[int, str, int, str], ...]
    expected_comments: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class ClickHouseCopyCommentsTestCase:
    description: str
    copy_kind: str
    expected_comments: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class ClickHouseRelationCommentsTestCase:
    description: str
    relation: str
    is_view: bool
    first: tuple[str | None, tuple[tuple[str, str | None], ...]]
    second: tuple[str | None, tuple[tuple[str, str | None], ...]]
    second_clears: bool
    expected_comments: tuple[tuple[str, str], ...]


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
class ClickHouseWrittenRowsTestCase:
    description: str
    # The value as SQLLoad sends it, escaped once under its `param_` name.
    sent: str
    expected_stored: str
