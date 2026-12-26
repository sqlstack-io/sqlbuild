from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.models import RelationGrant, RunStatementsCancellation
from sqlbuild.adapter.contract.types import MigrationTransfer


@dataclass(frozen=True)
class AdapterDurableCloneTestCase:
    description: str
    adapter: StrictAdapter
    source: str
    target: str
    expected_statements: tuple[str, ...]
    expected_supports_durable_clone: bool


@dataclass(frozen=True)
class AdapterCloneModeTestCase:
    description: str
    adapter: StrictAdapter
    source: str
    target: str
    hard_copy: bool
    expected_statements: tuple[str, ...]


@dataclass(frozen=True)
class AdapterEligibleMaxCursorSqlTestCase:
    description: str
    adapter: StrictAdapter
    cursor_column: str
    maximum_allowed: str
    is_date: bool
    expected_sql: str


@dataclass(frozen=True)
class AdapterManagedWriteSchemaCapabilityTestCase:
    description: str
    adapter: BaseAdapter
    expected_allows_implicit_schema: bool


@dataclass(frozen=True)
class RowDiffSampleSqlTestCase:
    description: str
    adapter: BaseAdapter
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class AdapterRelationAgeMetadataCapabilityTestCase:
    description: str
    adapter: StrictAdapter
    expected_supported: bool
    expected_synced: bool


@dataclass(frozen=True)
class AdapterMigrationStageTestCase:
    description: str
    adapter: BaseAdapter
    origin_is_transient: bool
    stage_is_transient: bool | None
    expected_transfer: MigrationTransfer
    expected_statements: tuple[str, ...]
    expected_fallback_statements: tuple[str, ...] = ()


@dataclass(frozen=True)
class AdapterTransactionalDdlTestCase:
    description: str
    adapter: BaseAdapter
    expected_transactional: bool


@dataclass(frozen=True)
class AdapterRenameColumnSqlTestCase:
    description: str
    adapter: StrictAdapter
    destination: str
    old_name: str
    new_name: str
    expected_statements: tuple[str, ...]


@dataclass(frozen=True)
class AdapterColumnMigrationStateTableTestCase:
    description: str
    adapter: StrictAdapter
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DatabricksColumnMappingTestCase:
    description: str
    property_rows: list[tuple[str, str]]
    expected_available: bool


@dataclass(frozen=True)
class RelationGrantCaptureTestCase:
    description: str
    adapter: BaseAdapter
    relation_type: str
    answers: tuple[list[tuple[object, ...]], ...]
    destination: str
    columns: tuple[str, ...]
    expected_query_fragment: str
    expected_statements: tuple[str, ...]


@dataclass(frozen=True)
class ViewReplaceTestCase:
    description: str
    adapter: BaseAdapter
    expected_statements: tuple[str, ...] | None


@dataclass(frozen=True)
class RelationRevokeTestCase:
    description: str
    adapter: BaseAdapter
    grants: tuple[RelationGrant, ...]
    destination: str
    expected_statements: tuple[str, ...]


@dataclass(frozen=True)
class AdapterStateTableDdlTestCase:
    description: str
    adapter: StrictAdapter
    render_method: str
    expected_create_fragment: str


@dataclass(frozen=True)
class RelationRowCountEstimateTestCase:
    description: str
    adapter: BaseAdapter
    metadata_rows: tuple[tuple[object, ...], ...]
    expected_row_count: int | None
    expected_detail: str | None
    expected_sql_fragment: str
    database: str | None = "analytics"
    schema: str | None = "dev"
    metadata_only: bool = False
    expected_byte_count: int | None = None
    expected_byte_count_basis: str | None = None
    metadata_columns: tuple[str, ...] = ()
    name: str = "orders"


@dataclass(frozen=True)
class BigQueryRowCountEstimateTestCase:
    description: str
    table_type: str
    num_rows: int | None
    expected_row_count: int | None
    expected_table_id: str = "proj.dev.orders"
    metadata_only: bool = False
    num_bytes: int | None = None
    expected_byte_count: int | None = None


@dataclass(frozen=True)
class DuckDbRowCountEstimateTestCase:
    description: str
    setup_sql: tuple[str, ...]
    schema: str | None
    name: str
    expected_row_count: int | None
    expected_detail: str | None = None


@dataclass(frozen=True)
class QueuedBackstopTestCase:
    """One adapter's item-deadline backstop for a statement that queues, then executes."""

    description: str
    adapter_type: type
    connection_factory: Callable[[Any], Any]
    expected_server_limit_seconds: int
    expected_backstop_seconds: float
    expected_cut_off: bool


@dataclass(frozen=True)
class StatementCancellationTestCase:
    description: str
    expected_limit_range: tuple[int, int]
    expected_asynchronous: bool


@dataclass(frozen=True)
class BigQueryJobDeadlineTestCase:
    """A BigQuery copy or load job submitted under a named limit, and the timeout it gets."""

    description: str
    operation: str
    limit: str
    layouts_differ: bool
    expected_timeouts: list[int | None]
    expected_deleted: tuple[str, ...]


@dataclass(frozen=True)
class BigQueryProbeExpiryTestCase:
    """A copy whose item limit runs out while it reads the destination's layout."""

    description: str
    layouts_differ: bool
    expected_submitted: int
    expected_deleted: tuple[str, ...]


@dataclass(frozen=True)
class BigQueryRefusedJobTestCase:
    """A BigQuery copy or load job started past its limit, and what reaches BigQuery."""

    description: str
    operation: str
    layouts_differ: bool
    expected_submitted: tuple[tuple[object, ...], tuple[str, ...]] = ((), ())


@dataclass(frozen=True)
class BigQueryQueuedJobTestCase:
    """One BigQuery job that waits in a queue before it runs."""

    description: str
    pending_polls: int
    poll_seconds: float
    expected_maximum_running_seconds: float


@dataclass(frozen=True)
class AdapterCursorLiteralEscapingTestCase:
    description: str
    adapter: StrictAdapter
    expected_literal: str
    expected_delete_bound: str


@dataclass(frozen=True)
class AdapterCursorBoundTextTestCase:
    description: str
    adapter: StrictAdapter
    expected_timestamp_sql: str
    expected_integer_sql: str


@dataclass(frozen=True)
class HistoryComputeTestCase:
    description: str
    adapter: type[BaseAdapter]
    expected_wakes_compute: bool


@dataclass(frozen=True)
class SchemaRowCountEstimatesTestCase:
    description: str
    adapter: BaseAdapter
    metadata_rows: tuple[tuple[object, ...], ...]
    pages: tuple[tuple[str, ...], ...]
    expected_estimates: tuple[tuple[int | None, str | None, int | None], ...]
    expected_reads: int
    expected_sql_fragment: str
    metadata_columns: tuple[str, ...] = ()


@dataclass(frozen=True)
class RebuiltTableRowCountTestCase:
    description: str
    engine: str
    total_rows: int | None
    expected_row_count: int | None


@dataclass(frozen=True)
class DatabricksRebuiltRowCountTestCase:
    description: str
    history: tuple[tuple[object, ...], ...]
    expected_row_count: int | None


@dataclass(frozen=True)
class OwnTableLocationTestCase:
    """An adapter, and how it names SQLBuild's own table when the target gives no database."""

    description: str
    adapter: BaseAdapter
    expected_relation: str


@dataclass(frozen=True)
class RunStatementsCancellationTestCase:
    """A warehouse's scripted answers to one adapter's run-statement check, and what it reports."""

    description: str
    adapter: StrictAdapter
    principal: str | None
    # A piece of SQL, and the rows successive statements containing it return.
    answers: tuple[tuple[str, tuple[tuple[tuple[object, ...], ...], ...]], ...]
    expected: RunStatementsCancellation
    # A piece of SQL, and how many statements sent contain it.
    expected_sent: tuple[tuple[str, int], ...] = ()
    run_id: str = "run-7"
    # Statements the run sent without its tag, which the check can't find.
    untagged_statements: int = 0


@dataclass(frozen=True)
class BigQueryRunJobsTestCase:
    """The jobs BigQuery lists for each user scope, and what the run-job check reports."""

    description: str
    principal: str | None
    worker: str
    jobs: tuple[tuple[str, str], ...]
    expected: RunStatementsCancellation
    expected_all_users: bool
    expected_cancelled: tuple[str, ...]
    list_all_denied: bool = False
    # Every listed job's API form; another user's job lacks its configuration when redacted.
    job_repr: tuple[tuple[str, object], ...] = (("configuration", {}),)


@dataclass(frozen=True)
class WarehouseQueryErrorTestCase:
    """An adapter whose warehouse fails the first query the run-statement check sends."""

    description: str
    adapter: StrictAdapter
    expected_result: RunStatementsCancellation


@dataclass(frozen=True)
class LostRunUserTestCase:
    """Scripted warehouse answers, and the user a starting write run records."""

    description: str
    adapter: BaseAdapter
    # A piece of SQL, and the rows successive statements containing it return.
    answers: tuple[tuple[str, tuple[tuple[tuple[object, ...], ...], ...]], ...]
    expected_user: str | None
    # Pieces of SQL that list or cancel statements, which a starting run never sends.
    expected_unsent: tuple[str, ...]


@dataclass(frozen=True)
class LostRunCancelErrorTestCase:
    """An adapter whose warehouse refuses to list running statements, and why a takeover fails."""

    description: str
    adapter: BaseAdapter
    expected_reason: str


@dataclass(frozen=True)
class SqlServerKillErrorTestCase:
    """The SQL Server error a KILL raises, and what the run-session check reports."""

    description: str
    error_number: int
    expected_result: RunStatementsCancellation


@dataclass(frozen=True)
class DatabricksHttpPathTestCase:
    """A Databricks connection's http_path, and why the run-statement check can't use it."""

    description: str
    http_path: str
    expected_error: str


@dataclass(frozen=True)
class DatabricksRunQueriesTestCase:
    """Query-history pages, keyed by method, status and page token, and the run's statements."""

    description: str
    http_path: str
    responses: dict[tuple[str, str | None, str | None], dict[str, Any]]
    expected_found: tuple[str, ...]
    expected_cancel_url: str
