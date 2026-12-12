from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from sqlbuild._native import MicrobatchLimitAction
from sqlbuild.executor.build.types import BuildStatus
from sqlbuild.executor.scheduling.types import ExecutionStatus


@dataclass(frozen=True)
class CappedWatermarkRejectionTestCase:
    description: str
    limit_action: MicrobatchLimitAction
    watermark_mode: str
    watermark_input_name: str
    intermediary_names: tuple[str, ...]
    expected_error_fragment: str


@dataclass(frozen=True)
class CappedFilterConsumerTestCase:
    description: str
    limit_action: MicrobatchLimitAction
    filter_input_name: str
    intermediary_names: tuple[str, ...]
    expected_model_names: tuple[str, ...]


@dataclass(frozen=True)
class PlainCappedConsumerTestCase:
    description: str
    materialized: str
    expected_model_names: tuple[str, ...]


@dataclass(frozen=True)
class UncappedWatermarkChainTestCase:
    description: str
    watermark_input_name: str
    intermediary_names: tuple[str, ...]
    expected_model_names: tuple[str, ...]


@dataclass(frozen=True)
class CappedIntermediateFilterTestCase:
    description: str
    expected_model_names: tuple[str, ...]


@dataclass(frozen=True)
class CappedIntermediateWatermarkTestCase:
    description: str
    expected_error_fragment: str


@dataclass(frozen=True)
class BuildExecutionTestCase:
    """Test case for build plan execution with a fake project."""

    description: str
    project_files: dict[str, str]
    expected_status: BuildStatus
    expected_success_count: int = 0
    expected_failure_count: int = 0
    expected_skipped_count: int = 0
    setup_sql: tuple[str, ...] = field(default_factory=tuple)
    run_audits: bool = True
    run_tests: bool = True
    fail_fast: bool = False
    allow_snapshot_schema_change: bool = False
    expected_model_statuses: tuple[tuple[str, ExecutionStatus], ...] = field(default_factory=tuple)
    expected_function_statuses: tuple[tuple[str, ExecutionStatus], ...] = field(
        default_factory=tuple
    )
    expected_function_error_fragments: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_function_error_codes: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_model_error_fragments: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_model_error_codes: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_test_error_codes: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_model_audit_count: int = 0
    expected_source_audit_count: int = 0
    expected_end_audit_count: int = 0
    expected_test_count: int = 0
    expected_warning_count: int = 0
    query_change_tracking: bool = True
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...] = field(
        default_factory=tuple
    )
    expected_missing_relations: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SnapshotTimestampExecutionTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    stale_setup_sql: tuple[str, ...]
    changed_setup_sql: tuple[str, ...]
    expected_validity_columns: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_stale_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_query: str


@dataclass(frozen=True)
class SnapshotHistoricalTimestampExecutionTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    changed_setup_sql: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_query: str


@dataclass(frozen=True)
class SnapshotCheckExecutionTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    unchecked_setup_sql: tuple[str, ...]
    checked_setup_sql: tuple[str, ...]
    expected_validity_columns: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_unchecked_rows: tuple[tuple[object, ...], ...]
    expected_checked_rows: tuple[tuple[object, ...], ...]
    expected_query: str


@dataclass(frozen=True)
class SnapshotHistoricalCheckExecutionTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    changed_setup_sql: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_query: str


@dataclass(frozen=True)
class SnapshotTimestampFailureTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    setup_sql: tuple[str, ...]
    expected_error_fragment: str


@dataclass(frozen=True)
class SnapshotCheckFailureTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    setup_sql: tuple[str, ...]
    expected_error_fragment: str


@dataclass(frozen=True)
class SnapshotSchemaChangeExecutionTestCase:
    description: str
    initial_project_files: dict[str, str]
    changed_project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    changed_setup_sql: tuple[str, ...]
    expected_status: BuildStatus
    expected_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_error_fragment: str = ""
    allow_snapshot_schema_change: bool = False
    expected_query: str = ""


@dataclass(frozen=True)
class SnapshotHardDeleteExecutionTestCase:
    description: str
    model_name: str
    project_files: dict[str, str]
    initial_setup_sql: tuple[str, ...]
    delete_setup_sql: tuple[str, ...]
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_deleted_rows: tuple[tuple[object, ...], ...]
    expected_query: str


@dataclass(frozen=True)
class TableTypeRoutingTestCase:
    description: str
    conversion_error: str | None
    expected_exit_code: int
    expected_conversions: tuple[tuple[str, int], ...]
    expected_order_rows: int
    expected_error_fragment: str | None = None


@dataclass(frozen=True)
class NodeErrorTestCase:
    description: str
    # The module and function that run one kind of node, and the node it raises `error` in.
    module: Any
    injection_point: str
    node: str
    error: Exception
    # How the failed node's message starts: the error's type, then its message.
    expected_reason: str
    # The nodes skipped because `node` failed; every other node succeeds.
    expected_skipped: tuple[str, ...]
    # The failed node's error code, the same in `--json` and on its failed event in Recall.
    expected_code: str


@dataclass(frozen=True)
class NodeOutcomesTestCase:
    description: str
    # Builds the stand-in for the function at `injection_point` (module, name).
    wrap: Callable[[], Callable[..., Any]]
    injection_point: tuple[Any, str]
    # Nodes' (status, how the error message starts).
    expected_outcomes: dict[str, tuple[str, str | None]]


@dataclass(frozen=True)
class DroppedConnectionTestCase:
    description: str
    # `_dispatch_model` wrapped to drop the node's connection.
    drop: Callable[[str, Callable[..., Any]], Callable[..., Any]]
    node: str
    expected_skipped: tuple[str, ...]
    # The connection warnings logged, one per replaced connection.
    expected_warnings: list[str]


@dataclass(frozen=True)
class UnrecordedLoadTestCase:
    description: str
    node: str
    expected_skipped: tuple[str, ...]
    # Lines the build's report shows, stripped.
    expected_lines: frozenset[str]


@dataclass(frozen=True)
class FailureCodeTestCase:
    description: str
    files: dict[str, str]
    # SQL run on the project's database before the command.
    setup_sql: tuple[str, ...]
    command: tuple[str, ...]
    # Whether the warehouse clones without copying, as Snowflake does.
    zero_copy_clone: bool
    expected_node: str
    expected_code: str
