"""Test types for build e2e tests."""

from __future__ import annotations

import subprocess
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

# The three columns `raw_orders` declares, as the source YAML lists them.
DECLARED_ORDER_SOURCE_COLUMNS: str = (
    "    columns:\n"
    "      - name: order_id\n        type: BIGINT\n"
    "      - name: amount\n        type: DECIMAL(18,3)\n"
    "      - name: ordered_at\n        type: TIMESTAMP\n"
)


@dataclass(frozen=True)
class AuditFactoryFailureBuildE2ETestCase:
    description: str
    expected_exit_code: int
    expected_rows: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class ExecutionLimitBuildE2ETestCase:
    description: str
    expected_exit_code: int
    expected_tables: bool


@dataclass(frozen=True)
class StuckAssetDeadlineE2ETestCase:
    description: str
    concurrency: int
    expected_error_code: str


@dataclass(frozen=True)
class MeasurementAuditCliE2ETestCase:
    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output: str


@dataclass(frozen=True)
class BuildE2ETestCase:
    """Test case for sqb build e2e verification."""

    description: str
    expected_exit_code: int
    expected_table_names: tuple[str, ...]
    expected_view_names: tuple[str, ...]
    expected_seed_names: tuple[str, ...]
    expected_fact_orders_data: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_fact_orders_python_udf_data: tuple[tuple[object, ...], ...] = field(
        default_factory=tuple
    )
    expected_customer_orders_table_function_data: tuple[tuple[object, ...], ...] = field(
        default_factory=tuple
    )
    expected_dim_customers_data: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_waffle_types_data: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_daily_revenue_data: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_daily_order_partitioned_data: tuple[tuple[object, ...], ...] = field(
        default_factory=tuple
    )


@dataclass(frozen=True)
class TableFunctionDependencyBuildE2ETestCase:
    description: str
    function_argument: int
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ReusableModelSchemaBuildE2ETestCase:
    description: str
    expected_rows: tuple[tuple[int, str], ...]


@dataclass(frozen=True)
class SeedWatermarkBuildE2ETestCase:
    description: str
    initial_seed: str
    changed_seed: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_plan_bounds: str


@dataclass(frozen=True)
class LoaderWatermarkBuildE2ETestCase:
    description: str
    initial_maximum: int
    changed_maximum: int
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]
    expected_plan_bounds: str


@dataclass(frozen=True)
class CappedMicrobatchBuildE2ETestCase:
    description: str
    limit_action: str
    expected_first_ids: tuple[int, ...]
    expected_final_ids: tuple[int, ...]
    run_count: int


@dataclass(frozen=True)
class CappedMicrobatchScenarioE2ETestCase:
    description: str
    expected_exit_code: int


@dataclass(frozen=True)
class CappedFilterJoinE2ETestCase:
    """Expected rows from a consumer that filters a capped producer and joins its source table."""

    description: str
    limit_action: str
    expected_ids: tuple[int, ...]


@dataclass(frozen=True)
class CappedWatermarkRejectionE2ETestCase:
    """Expected static rejection for a capped watermark producer."""

    description: str
    expected_exit_code: int
    expected_error_fragment: str
    expected_absent_relations: tuple[str, ...]


@dataclass(frozen=True)
class CalendarGrainCursorBoundaryE2ETestCase:
    """Expected capped daily suffix from a calendar-grain producer maximum."""

    description: str
    expected_batch_starts: tuple[str, ...]
    expected_exclusive_end: str


@dataclass(frozen=True)
class DeclaredKeysBuildE2ETestCase:
    """Test case for the audits a model's declared keys add to its build."""

    description: str
    customer_rows: str
    order_rows: str
    expected_exit_code: int
    expected_failed_audits: tuple[str, ...]
    expected_order_key_audit_runs: int


@dataclass(frozen=True)
class ModelContractErrorE2ETestCase:
    """Test case for an execution command stopping on a model contract error."""

    description: str
    command: str
    column_metadata: str
    query: str
    expected_fragment: str


@dataclass(frozen=True)
class DeclaredKeyCompileErrorE2ETestCase:
    """Test case for the compile errors a declared primary key raises."""

    description: str
    model_settings: str
    column_metadata: str
    expected_fragment: str


@dataclass(frozen=True)
class EnumContractBuildE2ETestCase:
    """Test case for enum-backed contract enforcement."""

    description: str
    selected_member: str
    expected_exit_code: int
    expected_stdout_fragment: str


@dataclass(frozen=True)
class ManifestArtifactGatingE2ETestCase:
    description: str
    expected_manifest_after_build: bool
    expected_manifest_after_compile_manifest: bool
    expected_manifest_after_build_manifest: bool


@dataclass(frozen=True)
class BuildNoTestsNoAuditsFlagE2ETestCase:
    """Test case for build test/audit opt-out flags."""

    description: str
    project_name: str
    command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...]
    unexpected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_exit_code: int = 0


@dataclass(frozen=True)
class DeferCloneBuildE2ETestCase:
    """Test case for direct-mode build defer clone behavior."""

    description: str
    project_name: str
    initial_upstream_sql: str
    changed_upstream_sql: str
    downstream_sql: str
    prod_build_command: tuple[str, ...]
    dev_build_command: tuple[str, ...]
    expected_stdout_fragments: tuple[str, ...]
    unexpected_stdout_fragments: tuple[str, ...]
    expected_prod_upstream_rows: tuple[tuple[object, ...], ...]
    expected_dev_upstream_rows: tuple[tuple[object, ...], ...]
    expected_dev_downstream_rows: tuple[tuple[object, ...], ...]
    expected_fingerprint_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SelectionAwareStalenessBuildE2ETestCase:
    description: str
    project_name: str
    initial_command: tuple[str, ...]
    mixed_command: tuple[str, ...]
    replan_command: tuple[str, ...]
    expected_mixed_stdout_fragments: tuple[str, ...]
    expected_replan_stdout_fragments: tuple[str, ...]
    unexpected_replan_stdout_fragments: tuple[str, ...]
    expected_c_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PythonBuildE2ETestCase:
    """Test case for direct build Python-node behavior."""

    description: str
    expected_exit_code: int
    expected_execution_fragments: tuple[str, ...]
    expected_table_names: tuple[str, ...]
    expected_notify_text: str
    expected_fact_orders_rows: tuple[tuple[object, ...], ...]
    expected_asset_payload: dict[str, object]
    expected_asset_materialized: str


@dataclass(frozen=True)
class PythonPersistedResultBuildE2ETestCase:
    """Test case for direct build persisted Python-node results."""

    description: str
    expected_exit_code: int
    expected_consumed_text: str
    expected_success_values: tuple[int, ...]
    expected_failed_status: str


@dataclass(frozen=True)
class PythonLoaderPersistedResultBuildE2ETestCase:
    """Test case for persisted direct-mode loader result summaries."""

    description: str
    expected_exit_code: int
    expected_loader_text: str


@dataclass(frozen=True)
class PythonLoaderStatusResultBuildE2ETestCase:
    """Test case for persisted failed/skipped direct-mode loader results."""

    description: str
    project_name: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PythonTargetIsolationBuildE2ETestCase:
    """Test case for target-scoped persisted Python-node reads."""

    description: str
    expected_exit_code: int
    expected_consumed_text: str
    expected_target_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DirectPythonBuildHardeningE2ETestCase:
    """Test case for direct build Python lifecycle hardening behavior."""

    description: str
    project_name: str
    command: tuple[str, ...]
    repo_files: dict[str, str]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_absent_tables: tuple[str, ...] = field(default_factory=tuple)
    expected_present_tables: tuple[str, ...] = field(default_factory=tuple)
    expected_markers: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_absent_paths: tuple[str, ...] = field(default_factory=tuple)
    expected_json_assets: tuple[tuple[str, str], ...] = field(default_factory=tuple)
    expected_json_status: str | None = None


@dataclass(frozen=True)
class PythonHooksBuildE2ETestCase:
    """Test case for build-time Python lifecycle hooks."""

    description: str
    expected_exit_code: int
    expected_orders_rows: tuple[tuple[object, ...], ...]
    expected_hook_log_rows: tuple[tuple[object, ...], ...]
    expected_output_fragments: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class PythonHookFailureBuildE2ETestCase:
    """Test case for build-time Python lifecycle hook failures."""

    description: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_present_tables: tuple[str, ...]
    expected_absent_tables: tuple[str, ...]
    model_sql: str | None = None
    hook_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class PythonHookSkipBuildE2ETestCase:
    """Test case for build-time Python lifecycle hook skips."""

    description: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_present_tables: tuple[str, ...]
    expected_absent_tables: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...] = ()


@dataclass(frozen=True)
class LongPythonHookNameBuildE2ETestCase:
    """Test case for CLI display of long Python hook names."""

    description: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SnapshotPythonHooksBuildE2ETestCase:
    """Test case for snapshot builds with Python lifecycle hooks."""

    description: str
    expected_exit_code: int
    expected_snapshot_rows: tuple[tuple[object, ...], ...]
    expected_hook_log_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class PythonHooksLifecycleMatrixBuildE2ETestCase:
    """Test case for build-time Python hooks across materialization kinds."""

    description: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_hook_log_rows: tuple[tuple[object, ...], ...]
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]


@dataclass(frozen=True)
class DirectChangesOnlyBuildE2ETestCase:
    """Test case for direct build changes-only behavior."""

    description: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_query_results: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_failed_sql_fragment: str | None = None


@dataclass(frozen=True)
class ModelBackedCursorBuildE2ETestCase:
    """Test case for model-backed cursor build e2e regression coverage."""

    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_table_names: tuple[str, ...]
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]
    expected_absent_runtime_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_full_refresh_exit_code: int = 0
    expected_full_refresh_error_fragment: str | None = None
    expected_full_refresh_counts: tuple[tuple[str, int], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class CursorObservationBuildE2ETestCase:
    """Builds whose successful incremental models must record their cursor MAX as observations."""

    description: str
    builds: int
    expected_observations: tuple[tuple[str, str, str, int], ...]


@dataclass(frozen=True)
class DisplayOnlyObservationE2ETestCase:
    """A wrong cursor observation that plan and build must ignore in favour of the live MAX.

    A misled build would append nothing; the live bound is inclusive, so it re-reads the MAX row.
    """

    description: str
    injected_observations: tuple[tuple[str, str, str], ...]
    added_seed_rows: str
    expected_row_counts: tuple[tuple[str, int], ...]


@dataclass(frozen=True)
class SourceColumnObservationE2ETestCase:
    """Commands after which each build, and no plan, must have recorded described source columns."""

    description: str
    commands: tuple[tuple[str, ...], ...]
    expected_observations: tuple[tuple[str, str, int], ...]


@dataclass(frozen=True)
class TextCursorWindowTestCase:
    description: str
    cursor_format: str
    promotion: str
    query: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str
    expected_ids: tuple[int, ...]


@dataclass(frozen=True)
class OrderThroughUnselectedE2ETestCase:
    """A selected model reading a selected ancestor through a model the build leaves out."""

    description: str
    middle_materialized: str
    # Whether the reader ends with its ancestor's new value, or the left-out table's stored one.
    expected_same_value: bool


@dataclass(frozen=True)
class ReadThroughUnselectedE2ETestCase:
    """A selected reader other than a model, reading a selected ancestor through a left-out view."""

    description: str
    select: tuple[str, ...]
    # The output line that starts the reader, which comes after orders end.
    expected_after_orders: str


@dataclass(frozen=True)
class AppendCursorBuildE2ETestCase:
    """Test case for append cursor lower-bound behavior across reruns."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_runtime_sql_fragment: str
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]


@dataclass(frozen=True)
class HandFilteredCursorE2ETestCase:
    """A build that creates a merge filtering `updated_at` against `__cursor_start()` by hand."""

    description: str
    comparison: str
    command: tuple[str, ...]
    expected_rows: tuple[tuple[int, int], ...]
    config_edit: tuple[str, str] = ("", "")


@dataclass(frozen=True)
class FullRefreshCursorFloorE2ETestCase:
    """A full refresh of a cursor model with a `cursor_start` floor and no hand-written filter."""

    description: str
    model: str
    expected_rows: tuple[tuple[int, int, int], ...]
    # `--select` the model alone, so its inputs are not rebuilt and the planner reads them.
    selection: tuple[str, ...] = ()


@dataclass(frozen=True)
class EmptyFloorRefreshE2ETestCase:
    """A full refresh of floored cursor models after their input was emptied."""

    description: str
    expected_counts: tuple[int, ...]


@dataclass(frozen=True)
class FullRefreshFloorPlanE2ETestCase:
    """The planned window of one model's full refresh when it has a `cursor_start` floor."""

    description: str
    model: str
    expected_bounds: dict[str, str]
    expected_batch_count: int | None


@dataclass(frozen=True)
class RaisedCursorFloorE2ETestCase:
    """An exclusive append whose `cursor_start` rises past the table's last row before a build."""

    description: str
    # Building the seed alone first loads the new rows, so the planner reads them, not the run.
    before_build: tuple[str, ...]
    build_args: tuple[str, ...]
    expected_rows: tuple[tuple[int, int, int], ...]


@dataclass(frozen=True)
class FormatChangeRefreshE2ETestCase:
    """A floored text cursor refreshed alone after its `cursor_format` and its input change."""

    description: str
    new_format: str
    expected_rows: tuple[tuple[str, int], ...]


@dataclass(frozen=True)
class TimestampCursorBuildOverrideE2ETestCase:
    """Test case for timestamp cursor override behavior in sqb build."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_runtime_sql_fragment: str
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]


@dataclass(frozen=True)
class SnapshotTimestampBuildE2ETestCase:
    """Test case for timestamp snapshot build behavior across CLI reruns."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_query: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotTimestampFailureBuildE2ETestCase:
    """Test case for timestamp snapshot build failures through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnapshotDmlFailureRollbackBuildE2ETestCase:
    """Test case for snapshot DML failure rollback behavior."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_initial_exit_code: int
    expected_failure_exit_code: int
    expected_error_fragments: tuple[str, ...]
    expected_query: str
    expected_rows_after_failure: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotCheckBuildE2ETestCase:
    """Test case for check snapshot build behavior across CLI reruns."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_query: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotHistoricalCheckBuildE2ETestCase:
    """Test case for historical check snapshot build behavior across CLI reruns."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_query: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotHistoricalTimestampBuildE2ETestCase:
    """Test case for historical timestamp snapshot build behavior across CLI reruns."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_query: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_changed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotCheckFailureBuildE2ETestCase:
    """Test case for check snapshot build failures through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnapshotFullRefreshFailureBuildE2ETestCase:
    """Test case for snapshot full-refresh safety failures through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    initial_command: tuple[str, ...]
    full_refresh_command: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SnapshotLeftoverRebuildTestCase:
    """A first snapshot full refresh whose final audit fails, then a retry over its rebuild."""

    description: str
    retry_command: tuple[str, ...]
    retry_plan: str
    expected_retry_exit_code: int
    expected_live_after_retry: bool


@dataclass(frozen=True)
class SnapshotFullRefreshSuccessBuildE2ETestCase:
    """Test case for confirmed snapshot full-refresh behavior through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    initial_command: tuple[str, ...]
    full_refresh_command: tuple[str, ...]
    expected_exit_code: int
    expected_query: str
    expected_initial_rows: tuple[tuple[object, ...], ...]
    expected_refreshed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotWaffleShopRerunBuildE2ETestCase:
    """Test case for a shallow multi-source snapshot rerun project."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql_by_round: tuple[tuple[str, ...], ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_query_results_by_round: tuple[
        tuple[tuple[str, tuple[tuple[object, ...], ...]], ...], ...
    ]


@dataclass(frozen=True)
class SnapshotSelectorBuildE2ETestCase:
    """Test case for snapshot dependency selector behavior through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    excluded_downstream_command: tuple[str, ...]
    downstream_command: tuple[str, ...]
    expected_exit_code: int
    expected_snapshot_query: str
    expected_snapshot_rows_after_excluded_downstream: tuple[tuple[object, ...], ...]
    expected_downstream_query: str
    expected_downstream_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotHookBuildE2ETestCase:
    """Test case for snapshot hook behavior through the CLI."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_hook_query: str
    expected_hook_rows: tuple[tuple[object, ...], ...]
    expected_snapshot_query: str
    expected_snapshot_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SnapshotFailureConsistencyBuildE2ETestCase:
    """Test case for snapshot consistency after failure paths."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    command: tuple[str, ...]
    expected_initial_exit_code: int
    expected_failure_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_snapshot_query: str
    expected_rows_after_failure: tuple[tuple[object, ...], ...]
    recovery_sql: tuple[str, ...] = field(default_factory=tuple)
    expected_rows_after_recovery: tuple[tuple[object, ...], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class TemplateExpressionsBuildE2ETestCase:
    """Test case for config-side template expression helpers."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    mutation_sql: tuple[str, ...]
    env: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_runtime_sql_fragment: str
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]


@dataclass(frozen=True)
class ExpressionSourceBuildE2ETestCase:
    """Test case for expression-backed source build coverage."""

    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_table_names: tuple[str, ...]
    expected_query_results: tuple[tuple[str, tuple[tuple[object, ...], ...]], ...]
    expected_runtime_fragments: tuple[str, ...]


@dataclass(frozen=True)
class QueryChangeTrackingBuildE2ETestCase:
    """Test case for query-change tracking e2e regression coverage."""

    description: str
    repo_files: dict[str, str]
    build_command: tuple[str, ...]
    plan_command: tuple[str, ...]
    expected_exit_code: int
    expected_fingerprint_models: tuple[str, ...]
    expected_unchanged_models: tuple[str, ...]


@dataclass(frozen=True)
class CliFailureBuildE2ETestCase:
    """Test case for expected CLI validation/build failures."""

    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_stderr_fragments: tuple[str, ...]
    verification_sql: str | None = None
    expected_verification_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)
    pre_commands: tuple[tuple[str, ...], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class QueryPropagationBuildE2ETestCase:
    """Test case for query-change propagation behavior across repeated CLI runs."""

    description: str
    repo_files: dict[str, str]
    initial_build_command: tuple[str, ...]
    plan_command: tuple[str, ...]
    mutation_file: str
    before_text: str
    after_text: str
    expected_exit_code: int
    expected_reasons: dict[str, str]
    expected_actions: dict[str, str] = field(default_factory=dict)
    expected_fingerprint_models: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SelectorSurfaceBuildE2ETestCase:
    """Test case for selector surface CLI behavior."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_stdout_fragments: tuple[str, ...]
    expected_stderr_fragments: tuple[str, ...]
    pre_commands: tuple[tuple[str, ...], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class BuildRunContextOutputE2ETestCase:
    """Test case for verbose build context output modes."""

    description: str
    command: tuple[str, ...]
    expected_context_fragments: tuple[str, ...]


@dataclass(frozen=True)
class RuntimeArtifactPreservationBuildE2ETestCase:
    """Test case for runtime artifact preservation behavior."""

    description: str
    initial_command: tuple[str, ...]
    rerun_command: tuple[str, ...]
    expected_runtime_paths: tuple[str, ...]
    expected_exit_code: int
    expected_compiler_cache_count: int
    expected_local_history: bool
    expected_compiled_paths: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class LifecycleCommandsBuildE2ETestCase:
    """Test case for core lifecycle command behavior."""

    description: str
    expected_exit_code: int
    expected_fresh_plan_fragments: tuple[str, ...]
    expected_test_fragment: str
    expected_audit_fragment: str
    expected_run_fragment: str
    expected_rerun_reasons: dict[str, str]
    expected_full_refresh_fragment: str
    expected_plan_ordered_fragments: tuple[str, ...] = field(default_factory=tuple)
    expected_build_ordered_fragments: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SchemaBackfillBuildE2ETestCase:
    """Test case for schema/backfill mutation behavior."""

    description: str
    mutate_model_file: str
    model_before_text: str
    model_after_text: str
    mutate_schema_file: str
    schema_before_text: str
    schema_after_text: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_plan_exit_code: int
    expected_reason: str
    expected_backfill_action: str | None = None
    expected_backfill_duration: str | None = None
    expected_warning_entries: tuple[tuple[str, str], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class MixedTimestampGrainBuildE2ETestCase:
    """Test case for mixed timestamp grain replay behavior."""

    description: str
    repo_files: dict[str, str]
    initial_command: tuple[str, ...]
    rerun_command: tuple[str, ...]
    expected_exit_code: int
    expected_window_fragment: str
    expected_row_count: int


@dataclass(frozen=True)
class ConcurrentMicrobatchBehaviorE2ETestCase:
    """One multi-run concurrent microbatch lifecycle expectation."""

    description: str
    expected_exit_code: int = 0


@dataclass(frozen=True)
class MicrobatchCommentsE2ETestCase:
    """A described concurrent microbatch model rebuilt as built, or as an older release left it."""

    description: str
    # Prepares the database for the rebuild and returns the generation history should keep.
    before_rebuild: Callable[[Path], str]
    expected_partition_counts: list[tuple[str, int]]
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class MicrobatchRebuildGenerationE2ETestCase:
    """A full refresh or full replay that fails, is promoted, or is promoted without its history."""

    description: str
    # `--full-refresh`, or nothing when a changed definition replays in full.
    attempt_flags: tuple[str, ...]
    attempt_value_expression: str
    # Run on the warehouse before the attempt, and after it with `{previous}` naming the previous
    # history's generation.
    before_attempt_sql: str
    after_attempt_sql: str
    following_value_expression: str
    # Whether the attempt succeeded, whether the next build wrote to the previous history or to a
    # pending one, whether it recomputed the window the previous history lacks, and whether the
    # live table holds that window's row afterwards.
    expected_outcome: tuple[bool, bool, bool, bool, bool]


@dataclass(frozen=True)
class StatelessSerialMicrobatchE2ETestCase:
    """Expected stateless serial behavior for one project capability setting."""

    description: str
    settings_toml: str
    expected_complexity_warning_count: int
    expected_state_table_count: int


@dataclass(frozen=True)
class MicrobatchDeclaredTypeE2ETestCase:
    """A microbatch model declaring a type its source does not produce, built over two loads."""

    description: str
    on_schema_change: str
    expected_rows: tuple[tuple[object, ...], ...] = ((1, "a"), (2, "b"))
    expected_id_type: str = "BIGINT"


@dataclass(frozen=True)
class MicrobatchReconciliationPolicyE2ETestCase:
    """Expected state facts after rebuilding with missing completion history."""

    description: str
    policy: str
    expected_synthetic: int
    expected_minimum_recovery: int
    expected_warning_fragment: str
    expected_fingerprint_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class AuditFailureBuildE2ETestCase:
    """Test case for audit failure CLI behavior."""

    description: str
    repo_files: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_failure_fragment: str
    expected_retained_relation_fragment: str


@dataclass(frozen=True)
class CompileJsonRaisedErrorE2ETestCase:
    """Expected JSON report for a compile that stops on a raised error."""

    description: str
    repo_files: dict[str, str]
    expected_code: str
    expected_message_fragment: str
    expected_help_fragment: str | None


@dataclass(frozen=True)
class CompileJsonBuildE2ETestCase:
    """Test case for compile JSON behavior."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_model_names: tuple[str, ...]
    expected_sql_fragments: tuple[str, ...]
    expected_warning_count: int = 0
    expected_diagnostic_codes: tuple[str, ...] = field(default_factory=tuple)
    expected_pre_hooks: tuple[dict[str, object], ...] = field(default_factory=tuple)
    expected_post_hooks: tuple[dict[str, object], ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class DagJsonBuildE2ETestCase:
    """Test case for dag JSON behavior."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_project_name: str
    expected_node_ids: tuple[str, ...]
    expected_edge_pairs: tuple[tuple[str, str], ...]
    expected_check_ids: tuple[str, ...]
    expected_absent_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DiamondDagE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_fragments: tuple[str, ...]
    expected_max_lines_per_node: int


@dataclass(frozen=True)
class DiamondDagJsonE2ETestCase:
    description: str
    expected_node_ids: tuple[str, ...]
    expected_edge_count: int


@dataclass(frozen=True)
class PlanCommandBuildE2ETestCase:
    """Test case for plan command surface behavior."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_stdout_fragments: tuple[str, ...]
    expected_stderr_fragments: tuple[str, ...]


@dataclass(frozen=True)
class RemoveColumnSemanticsBuildE2ETestCase:
    """Test case for remove-column mutation semantics."""

    description: str
    mutate_file: str
    before_text: str
    after_text: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_reason: str
    expected_backfill_action: str
    expected_backfill_duration: str | None
    expected_warning_count: int


@dataclass(frozen=True)
class SnapshotReappearingKeyBuildE2ETestCase:
    """Test case for hard-deleted keys that reappear in historical check snapshots."""

    description: str
    repo_files: dict[str, str]
    initial_seed_sql: str
    observation_sql_by_round: tuple[tuple[str, ...], ...]
    history_query_template: str
    expected_incremental_rows_by_round: tuple[tuple[tuple[object, ...], ...], ...]
    expected_full_history_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ViewContractE2ETestCase:
    """Test case for an enforced contract on a view whose columns are known only at runtime."""

    description: str
    declared_columns: str
    expected_returncode: int
    expected_output: str
    expected_downstream_tables: int


@dataclass(frozen=True)
class DynamicColumnContractE2ETestCase:
    description: str
    expected_rows: tuple[tuple[object, ...], ...]
    name_pattern_entry: str = ""


@dataclass(frozen=True)
class DynamicColumnRejectionE2ETestCase:
    """Test case for a dynamic column name pattern that fails a build."""

    description: str
    name_pattern_entry: str
    expected_output: str
    expected_returncode: int = 1


@dataclass(frozen=True)
class ReplayFullRebuildE2ETestCase:
    """Test case for full-history replay of an existing incremental model."""

    description: str
    target_table: str
    changed_model_path: str
    changed_model_sql: str
    rebuild_command: tuple[str, ...]
    expected_plan_fragments: tuple[str, ...]


@dataclass(frozen=True)
class WindowLimitedReplayE2ETestCase:
    """Test case for incremental runs that must stay window-limited."""

    description: str
    changed_model_sql: str
    source_mutation_sql: str
    expected_plan_fragments: tuple[str, ...]
    changed_rows_sql: str
    expected_changed_rows: int
    expected_total_rows: int


@dataclass(frozen=True)
class SqlHookIdentityBuildE2ETestCase:
    """Test case for model version identity after a SQL hook resource edit."""

    description: str
    removed_hook_path: str
    added_hook_path: str
    added_hook_contents: str
    expected_reason: str


@dataclass(frozen=True)
class PythonNodeIdentityBuildE2ETestCase:
    """Test case for Python node version identity after one decorator-input edit."""

    description: str
    edited_path: str
    original_text: str
    edited_text: str
    expected_asset_identity_status: str
    expected_loader_version_count: int


@dataclass(frozen=True)
class DroppedIncrementalRelationE2ETestCase:
    description: str
    incremental_strategy: str
    expected_rows: tuple[tuple[int, str], ...]


@dataclass(frozen=True)
class PythonHelperPackageIdentityE2ETestCase:
    """Test case for node identity after editing a relative-import helper package."""

    description: str
    edited_path: str
    original_text: str
    edited_text: str
    expected_identity_status: str
    expected_version_count: int
    expected_changed_modules: tuple[str, ...] = ()


@dataclass(frozen=True)
class ScopedDeclarationBuildE2ETestCase:
    description: str
    expected_exit_code: int
    expected_checks: dict[tuple[str, str | None], str]
    expected_hook_rows: tuple[tuple[str, int], ...]


@dataclass(frozen=True)
class ScopedDeclarationScopeE2ETestCase:
    description: str
    target: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SeedAuditBuildE2ETestCase:
    description: str
    seed_csv: str
    expected_exit_code: int
    expected_status: str
    expected_dependent_table: bool


@dataclass(frozen=True)
class AttachedAuditGateBuildE2ETestCase:
    description: str
    target_kind: str
    target_name: str
    audit_name: str
    dependant_name: str
    order_code: str
    expected_exit_code: int
    expected_status: str
    expected_dependant_built: bool
    target_query: str
    expected_target_rows: tuple[tuple[str, ...], ...]
    concurrency: int = 1


@dataclass(frozen=True)
class AttachedAuditGateSummaryE2ETestCase:
    description: str
    target_kind: str
    order_code: str
    expected_exit_code: int
    expected_summary: str
    expected_rows_pattern: str = ""
    """Consecutive progress lines, such as a seed row and the audit nested under it."""


@dataclass(frozen=True)
class AttachedAuditGateAttemptE2ETestCase:
    description: str
    target_kind: str
    order_code: str
    expected_target_event: tuple[str, str | None]


@dataclass(frozen=True)
class AttachedAuditGateCycleE2ETestCase:
    description: str
    target_kind: str
    read: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class AttachedAuditGatePartialBuildE2ETestCase:
    description: str
    target_kind: str
    select: str
    replaced_read_sql: str
    expected_exit_code: int
    expected_check: tuple[str, str]
    unselected_asset: str


@dataclass(frozen=True)
class AttachedAuditGateNoAuditsE2ETestCase:
    description: str
    target_kind: str
    order_code: str
    target_query: str
    expected_target_rows: tuple[tuple[str, ...], ...]


@dataclass(frozen=True)
class NestedSourceGateE2ETestCase:
    description: str
    raw_code: str
    expected_exit_code: int
    expected_checks: dict[tuple[str, str], tuple[str, str]]
    expected_orders_built: bool


@dataclass(frozen=True)
class AuditExecutionErrorE2ETestCase:
    description: str
    audit_kind: str
    severity: str
    concurrency: int
    expected_attachment_kind: str
    expected_asset_statuses: dict[str, str]


@dataclass(frozen=True)
class AuditExecutionErrorTerminalE2ETestCase:
    description: str
    audit_kind: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class AuditReadPlanE2ETestCase:
    description: str
    select: str
    expected_error_fragment: str


@dataclass(frozen=True)
class ExplicitReferenceBuildE2ETestCase:
    """A build of a project using typed macro references and Python hook reads."""

    description: str
    overrides: dict[str, str]
    expected_exit_code: int
    expected_dag_edges: tuple[tuple[str, str], ...]
    expected_customer_counts: tuple[tuple[object, ...], ...]
    expected_order_before: tuple[str, str]


@dataclass(frozen=True)
class ExplicitReferencePythonDependencyE2ETestCase:
    """Python nodes declaring seed and model dependencies, built and checked end to end."""

    description: str
    select: tuple[str, ...]
    expected_dag_edges: tuple[tuple[str, str], ...]
    expected_checked_asset_ids: tuple[str, ...]
    expected_order_before: tuple[str, str]
    expected_country_counts: tuple[tuple[object, ...], ...]
    expected_check_row_pattern: str


@dataclass(frozen=True)
class CollectedCompileDiagnosticsE2ETestCase:
    """A project with several compile violations, all reported by one compile."""

    description: str
    overrides: dict[str, str]
    expected_output_fragments: tuple[str, ...]
    expected_json_diagnostics: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class ExplicitReferenceFailureE2ETestCase:
    """A project whose references are not explicit, and the failure it reports."""

    description: str
    overrides: dict[str, str]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ExplicitReferenceRuntimeWarningE2ETestCase:
    """A build whose Python SQL hard-codes a project relation only at run time."""

    description: str
    overrides: dict[str, str]
    enforce_explicit: bool
    expected_exit_code: int
    expected_warning_fragments: tuple[str, ...]
    expected_final_line_prefix: str


@dataclass(frozen=True)
class CrossBoundarySelectionE2ETestCase:
    """A both-way selector over tasks that read a model and, separately, its upstream."""

    description: str
    select: tuple[str, ...]
    expected_ran: tuple[str, ...]
    expected_not_ran: tuple[str, ...]


@dataclass(frozen=True)
class PythonSourceDeferralE2ETestCase:
    """Python reads of a managed source under a target that defers source reads."""

    description: str
    select: tuple[str, ...]
    expected_counts: dict[str, int]
    expected_check_pattern: str


@dataclass(frozen=True)
class PythonSourceTaskOnlyE2ETestCase:
    """A task selected alone whose declared source no selected SQL resource reads."""

    description: str
    target_config: str
    expected_task_count: int


@dataclass(frozen=True)
class UnrenderedMacroArgumentE2ETestCase:
    """A model passing typed references its macro does not render."""

    description: str
    model_sql: str
    expected_dag_edges: tuple[tuple[str, str], ...]
    expected_built: tuple[str, ...]


@dataclass(frozen=True)
class SqlHookReadBuildE2ETestCase:
    """SQL hooks whose references a build must resolve and order like model SQL."""

    description: str
    select: tuple[str, ...]
    expected_counts: dict[str, int]
    expected_order_before: tuple[str, str]


@dataclass(frozen=True)
class SqlHookReadCycleE2ETestCase:
    """A SQL hook that reads a model built from the model running the hook."""

    description: str
    overrides: dict[str, str]
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class AwareCursorDateWatermarkE2ETestCase:
    description: str
    plan_args: tuple[str, ...]
    expected_plan_fragment: str
    expected_event_ids: tuple[int, ...]


@dataclass(frozen=True)
class PythonNodeSelectionE2ETestCase:
    """Python nodes selected with or without their SQL upstreams."""

    description: str
    select: tuple[str, ...]
    expected_exit_code: int
    expected_output_patterns: tuple[str, ...]
    expected_row_counts: dict[str, int]
    expected_node_counts: dict[str, int]
    expected_missing_tables: tuple[str, ...] = ()
    orders_sql: str = (
        'MODEL (description "Test model.", '
        'materialized table);\nSELECT order_id FROM __source("raw_orders")\n'
    )
    existing_sql: str = ""


@dataclass(frozen=True)
class QueryFingerprintEditE2ETestCase:
    """One authored edit and the plan reasons the token fingerprint must produce."""

    description: str
    edits: tuple[tuple[str, str, str], ...]
    format_flags: tuple[str, ...]
    expected_format_summary: str
    expected_reasons: dict[str, str]


@dataclass(frozen=True)
class TerminalBuildFailureE2ETestCase:
    description: str
    command: tuple[str, ...]
    model_replacements: tuple[tuple[str, str, str], ...]
    expected_screen_fragments: tuple[str, ...]
    columns: int = 120


@dataclass(frozen=True)
class EmptyCursorInputsFirstBuildE2ETestCase:
    """A first build over empty cursor inputs, followed by a build once data arrives."""

    description: str
    model_sql: str
    rows_sql: str
    expected_reason: str
    expected_rows_after_load: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class EmptyCursorInputsIncrementalE2ETestCase:
    """An incremental run after the cursor inputs were emptied."""

    description: str
    command: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]
    expected_json_empty_inputs: tuple[str, ...] | None


@dataclass(frozen=True)
class CursorBoundsNarrationE2ETestCase:
    """A rebuild of a cursor model whose warehouse state inspection reads cursor bounds."""

    description: str
    command: tuple[str, ...]
    warehouse_sql: str
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class CursorModelWithoutInputsCompileE2ETestCase:
    """A cursor-based incremental model that reads no inputs."""

    description: str
    command: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]
    expected_json_location: tuple[int, int, int] | None


@dataclass(frozen=True)
class DeltaFailureRetentionE2ETestCase:
    """A real incremental build failure after the delta relation was created."""

    description: str
    failing_rows_sql: str
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class EmptyCursorInputsRebuildRefusalE2ETestCase:
    """A rebuild that would replace a loaded destination with the result of empty inputs."""

    description: str
    model_sql: str
    changed_model_sql: str
    command: tuple[str, ...]
    rows_sql: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_output_fragments: tuple[str, ...]
    expected_json_error_code: str | None


@dataclass(frozen=True)
class WaitingOnEmptyInputsE2ETestCase:
    """An incremental run where one cursor input is empty while another has new rows."""

    description: str
    command: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]
    expected_json_empty_inputs: tuple[str, ...] | None


@dataclass(frozen=True)
class EmptyRuntimeInputLabelE2ETestCase:
    """An empty cursor input rebuilt in the same run, labelled by its project name."""

    description: str
    changed_upstream_sql: str
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SameRunEmptyInputsE2ETestCase:
    """Empty cursor inputs whose staging views are rebuilt earlier in the same run."""

    description: str
    emptying_sql: str
    command: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...]
    expected_json_empty_inputs: tuple[str, ...] | None
    expected_json_waiting_on_empty_inputs: bool | None
    expected_json_warnings: tuple[str, ...]


@dataclass(frozen=True)
class UntypedCursorOverrideSelectionE2ETestCase:
    """Untyped cursor flags over a selection that does or does not mix cursor types."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ModelConfigEnginesBuildE2ETestCase:
    """Building a project whose models layer and validate config."""

    description: str
    overrides: dict[str, str]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_relations: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class WarehouseConnectionFailureE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_stderr_fragments: tuple[str, ...]
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class StandaloneAuditRowE2ETestCase:
    description: str
    status_values: tuple[str, ...]
    expected_exit_code: int
    expected_rows: tuple[str, ...]


@dataclass(frozen=True)
class SnapshotValidityColumnsTestCase:
    """A snapshot's validity column config and the column names its built relation holds."""

    description: str
    validity_config: str
    expected_columns: tuple[str, ...]


@dataclass(frozen=True)
class MaterializationTypeChangeTestCase:
    """A built model's materialization change and the relation type each build leaves."""

    description: str
    materializations: tuple[str, ...]
    expected_table_types: tuple[str, ...]


@dataclass(frozen=True)
class ViewToFullRefreshTestCase:
    """A view model switched to a build-aside materialization, then fully refreshed repeatedly."""

    description: str
    model_header: str
    full_refresh_count: int
    expected_relations: list[tuple[str, str]]
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class TargetConcurrencyE2ETestCase:
    description: str
    target_concurrency: str
    local_settings: str
    command: tuple[str, ...]
    expected_fragment: str


@dataclass(frozen=True)
class TargetMicrobatchWarningE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_warning_count: int


@dataclass(frozen=True)
class MicrobatchBatchProgressE2ETestCase:
    """Per-batch microbatch progress lines for captured and terminal output."""

    description: str
    run: Callable[..., subprocess.CompletedProcess[str]]
    expected_batches: tuple[tuple[str, str, str], ...]


@dataclass(frozen=True)
class DeferredMigrationOriginE2ETestCase:
    """A deferred reference to a renamed model under different deferred-target states."""

    description: str
    prod_sql: str
    expected_order_ids: tuple[int, ...]
    expect_note: bool


@dataclass(frozen=True)
class UnbuiltDependencyBuildE2ETestCase:
    """A build whose failed model leaves a reader that must be skipped, not run."""

    description: str
    repo_files: dict[str, str]
    expected_stdout_fragments: tuple[str, ...]
    unexpected_stdout_fragments: tuple[str, ...]
    build_arguments: tuple[str, ...] = ()


@dataclass(frozen=True)
class UnbuiltDependencyJsonE2ETestCase:
    """A `--json` build whose skipped assets must name their cause and count as nodes."""

    description: str
    repo_files: dict[str, str]
    expected_outcomes: dict[str, tuple[str, str | None]]
    expected_node_counts: tuple[int, int, int, int]


@dataclass(frozen=True)
class NoLoadBuildE2ETestCase:
    """A build with loading off over a managed source holding a NULL, and what it must do."""

    description: str
    second_build: tuple[str, ...]
    project_settings: str
    expected_exit_code: int
    expected_audit_reported: bool
    expected_order_rows: int = 2


@dataclass(frozen=True)
class HookSkippedAuditBuildE2ETestCase:
    """A rebuild where a hook skips a model that already exists, and its end audit's outcome."""

    description: str
    hooked_model: str
    expected_exit_code: int
    expected_stdout_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ConnectionStorageKeyBuildE2ETestCase:
    """A key a DuckDB connection doesn't take, and the problem the build is refused with."""

    description: str
    connection_key: str
    expected_problem: str


@dataclass(frozen=True)
class SourceEndAuditBuildE2ETestCase:
    """A build over an unread source whose table is missing, and whether its audit runs."""

    description: str
    build_arguments: tuple[str, ...]
    expected_exit_code: int
    expected_audit_reported: bool


@dataclass(frozen=True)
class PythonCheckBuildE2ETestCase:
    """A build whose Python check returns `check_body`, and the footer and exit it must end with."""

    description: str
    check_decorator: str
    check_body: str
    expected_exit_code: int
    expected_footer_fragment: str


@dataclass(frozen=True)
class DuckDbAttachE2ETestCase:
    """A DuckDB project attaching a second database file, built with some connections."""

    description: str
    concurrency: int
    expected_archived_rows: list[tuple[object, ...]]
    attach_path: str = "archive.duckdb"
    expected_archive_root: str = "project"


@dataclass(frozen=True)
class QuotedMixedCaseColumnsBuildE2ETestCase:
    """A source and a model output with quoted mixed-case columns, through every command."""

    description: str
    expected_export_rows: list[tuple[object, ...]]
    expected_test_fragment: str
    expected_scenario_fragment: str


@dataclass(frozen=True)
class QuotedContractE2ETestCase:
    """An enforced contract whose declared name the model produces as a quoted camelCase alias."""

    description: str
    declared_name: str
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class QuotedIncrementalWriteE2ETestCase:
    """A DuckShop incremental model whose output column name needs quoting, built twice."""

    description: str
    model: str
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class QuotedConfiguredColumnsE2ETestCase:
    """A snapshot key and a microbatch cursor configured with quoted camelCase names."""

    description: str
    unique_key: str
    cursor: str
    expected_history_rows: list[tuple[object, ...]]
    expected_activity_rows: list[tuple[object, ...]]


class ChangedWarehouse(NamedTuple):
    """One adapter's changed-builds project: configuration, raw tables and how to query it."""

    name: str
    project_toml: str
    warehouse_file: str
    raw_tables_sql: tuple[str, ...]
    consumption_table: str
    orders_table: str
    customers_table: str
    slow_scan_cte: str
    execute: Callable[[Path, str], list[tuple[object, ...]]]
    after_kill_sql: tuple[str, ...] = ()


class ChangedBuildStep(NamedTuple):
    """One mutation of the warehouse or project followed by one build."""

    description: str
    warehouse_sql: tuple[str, ...]
    project_files: dict[str, str]
    arguments: tuple[str, ...]


@dataclass(frozen=True)
class ChangedBuildE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    expected_ran: tuple[tuple[str, frozenset[str]], ...]


@dataclass(frozen=True)
class ChangedAuditEditE2ETestCase:
    """One edit to an audit, the factory or helper behind one, and the models `--changed` reruns."""

    description: str
    path: str
    old_text: str
    new_text: str
    expected_ran: frozenset[str]


@dataclass(frozen=True)
class ChangedCrashE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    expected_ran: frozenset[str]
    expected_killed_rows: list[tuple[object, ...]]


class ChangedFailedBuildOutcome(NamedTuple):
    """A build failing the append log, a repair build, then a `--changed` build within the skew."""

    failed: tuple[int, frozenset[str]]
    repaired: tuple[int, frozenset[str]]
    again: tuple[int, frozenset[str]]
    appended_rows: tuple[int, int]
    phases: dict[str, list[str]]


class ChangedInFlightOutcome(NamedTuple):
    """A `--changed` build of the append log and downstream after a build killed while it wrote."""

    killed: list[str]
    ran: frozenset[str]
    phases: list[str]


@dataclass(frozen=True)
class ChangedFailedBuildE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    repair_arguments: tuple[str, ...]
    expected_outcome: ChangedFailedBuildOutcome


@dataclass(frozen=True)
class ChangedInFlightE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    expected_outcome: ChangedInFlightOutcome


@dataclass(frozen=True)
class ChangedReachE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    expected_redefined: frozenset[str]
    expected_summary: str
    expected_plan_lines: tuple[str, ...]
    expected_job_run: frozenset[str]
    expected_reach_all: frozenset[str]


@dataclass(frozen=True)
class ChangedTwoUpE2ETestCase:
    description: str
    warehouse: ChangedWarehouse
    expected_crm_run: frozenset[str]
    expected_downstream: frozenset[str]


@dataclass(frozen=True)
class ChangedReadSideE2ETestCase:
    """A read-side asset over models `--changed` leaves alone, with the build it follows."""

    description: str
    warehouse: ChangedWarehouse
    overlays: tuple[Path, ...]
    redefined_model: str
    redefinition: str
    expected_ran: frozenset[str]
    expected_calls: tuple[str, ...]
    expected_assets: tuple[tuple[str, str, str | None], ...]
    expected_checks: tuple[tuple[str, str], ...]
    expected_control_calls: tuple[str, ...]


@dataclass(frozen=True)
class PythonUpstreamResultE2ETestCase:
    """A Python node selected without its Python upstream, before and after the upstream builds."""

    description: str
    select: str
    upstream_select: str
    expected_error: str


@dataclass(frozen=True)
class WarehouseRoundTripE2ETestCase:
    """A build of orders -> score task -> partner loader -> source -> scored model."""

    description: str
    project_settings: str
    task_body: str
    expected_exit_code: int
    expected_output_order: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]
    expected_scored_rows: tuple[tuple[object, ...], ...] | None
    expected_scored_table_exists: bool = True


@dataclass(frozen=True)
class ChangedRoundTripE2ETestCase:
    """A second round-trip build with `build_flags`, after changing `orders` and `extra_files`."""

    description: str
    orders_sql: str
    expected_output_fragments: tuple[str, ...]
    expected_scored_rows: tuple[tuple[object, ...], ...]
    build_flags: tuple[str, ...] = ("--changed",)
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class IgnoredAuditFailureE2ETestCase:
    """One blocking path built with audit failures held back or ignored."""

    description: str
    project_files: dict[str, str]
    seed_sql: str
    settings_toml: str
    build_args: tuple[str, ...]
    expected_exit_code: int
    expected_tables: dict[str, int]
    expected_audit_results: tuple[tuple[str, str, bool], ...]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class IgnoredAuditFailureCommandE2ETestCase:
    """A command whose output says whether audit failures are ignored, or refuses the flags."""

    description: str
    settings_toml: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_missing_fragments: tuple[str, ...]


@dataclass(frozen=True)
class PythonTargetConfigBuildE2ETestCase:
    """Test case for the active target's settings seen by Python nodes and loaders."""

    description: str
    project_target_lines: str
    local_target_lines: str
    expected_settings: dict[str, object]
    extra_files: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class UnresolvedTargetSinkE2ETestCase:
    """Test case for a sink provider under a target the project can't resolve."""

    description: str
    command: tuple[str, ...]
    expected_returncode: int
    expected_output: str
    expected_setups: list[object]


@dataclass(frozen=True)
class CtxTargetSchemaE2ETestCase:
    """Test case for commands under a target schema that resolves only inside a model."""

    description: str
    target_schema: str
    expected_model_schema: str
    expected_loader_schema: str | None


@dataclass(frozen=True)
class PreservedTargetNodeResultsE2ETestCase:
    """A target's location settings, and where two builds' and a load's node results land."""

    description: str
    target_lines: str
    source_location: str
    expected_results_schema: str
    expected_loader_results_schema: str
    expected_runs_per_node: int
    cli_args: tuple[str, ...] = ()


@dataclass(frozen=True)
class PreservedTargetRefusalE2ETestCase:
    """A preserved target without a usable default schema and the compile error it must print."""

    description: str
    python_files: dict[str, str]
    expected_error: str
    target_lines: str = ""


@dataclass(frozen=True)
class PlanAfterBuildsE2ETestCase:
    """A target's location settings, and the line `sqb plan` prints for a task after two builds."""

    description: str
    target_lines: str
    expected_plan_line: str
    plan_args: tuple[str, ...] = ()


@dataclass(frozen=True)
class PlanAfterTargetChangeE2ETestCase:
    """Location settings before and after a change, and the plan line for the task."""

    description: str
    earlier_target_lines: str
    target_lines: str
    expected_plan_line: str


@dataclass(frozen=True)
class LoaderSchemaJanitorE2ETestCase:
    """A janitor setting, and loaders' fingerprint rows left in the loader schema after it runs."""

    description: str
    janitor_lines: str
    expected_loader_fingerprints: int
    expected_output: str


@dataclass(frozen=True)
class AdapterDefaultResultsFallbackE2ETestCase:
    """Results left in the adapter default by an earlier build, and the loader rebuilt after it."""

    description: str
    target_schema: str
    rebuilt_loader: str
    kept_loader: str
    reading_task: str
    expected_payload_keys: tuple[str, str]


@dataclass(frozen=True)
class DiscoveredNodesE2ETestCase:
    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_output_patterns: tuple[str, ...]
    expected_runs: tuple[str, ...]


@dataclass(frozen=True)
class DeclaredTargetsCompileTestCase:
    """A project whose file at `path` holds `source`, compiled on its default target."""

    description: str
    path: str
    source: str
    expected_exit_code: int
    expected_output_patterns: tuple[str, ...]


@dataclass(frozen=True)
class DeclaredTargetsPlanTestCase:
    """A plan of the project's prod-only Python nodes on `target`."""

    description: str
    target: str
    expected_output_patterns: tuple[str, ...]
    unexpected_output_patterns: tuple[str, ...]


@dataclass(frozen=True)
class DeclaredTargetsBuildTestCase:
    """A build with `flags` of prod-only nodes, a dependent, and an asset on every target."""

    description: str
    flags: tuple[str, ...]
    expected_output_patterns: tuple[str, ...]
    expected_runs: tuple[str, ...]


@dataclass(frozen=True)
class DeclaredTargetsRoundTripTestCase:
    """A build on `target` of a prod-only loader that loads after an asset, inside the SQL build."""

    description: str
    target: str
    expected_runs: tuple[str, ...]


@dataclass(frozen=True)
class CursorWindowFloorTestCase:
    description: str
    select: tuple[str, ...]
    window: tuple[str, str]
    expected_returncode: int
    expected_output_fragments: tuple[str, ...]
    expected_json_rows: dict[str, dict[str, str]]
    expected_warning_fragments: dict[str, str]
    expected_rows: dict[str, tuple[str, ...]]


class BlockedAssetBuild(NamedTuple):
    """A build whose asset waited for the test: whether a line showed first, its output and exit."""

    shown_before_release: bool
    output: str
    returncode: int


FAN_OUT_EXPORTS: tuple[str, ...] = ("export_1", "export_2", "export_3", "export_4")
FAN_OUT_SLEEP_SECONDS: float = 1.0


@dataclass(frozen=True)
class PythonFanOutBuildTestCase:
    """A root feeding independent sleeping assets, built at one `concurrency`."""

    description: str
    concurrency: int
    exports_read_a_model: bool
    expected_most_at_once: int
    expected_fan_out_at_most_seconds: float


class PythonFanOutBuild(NamedTuple):
    """How a fan-out build went: its exit and output, and how its Python nodes ran."""

    returncode: int
    output: str
    most_at_once: int
    fan_out_seconds: float
    upstream_gaps: dict[str, float]
    logged_exporters: list[tuple[str, str]]
    recalled_exporters: list[tuple[str, str]]


ITEM_FAN_OUT_ITEMS: int = 8


@dataclass(frozen=True)
class PythonItemFanOutTestCase:
    """An asset of `ITEM_FAN_OUT_ITEMS` sleeping items whose set allows them all at once."""

    description: str
    concurrency: int
    items_read_a_model: bool
    expected_most_at_once: int


class PythonItemFanOutBuild(NamedTuple):
    """How an item fan-out build went: its exit and output, and how its items ran."""

    returncode: int
    output: str
    items_run: int
    most_at_once: int


@dataclass(frozen=True)
class SourceLoadStartTestCase:
    """Three exports each feeding a managed source's loader, the second export slow."""

    description: str
    exports_read_a_model: bool
    concurrency: int
    expected_first_load_before_slow_export_ended: bool
    expected_most_at_once: int


SOURCE_LOAD_SLOW_SECONDS: float = 2.0


class SourceLoadStartBuild(NamedTuple):
    """When each load started against its exports: its exit, output and timeline marks."""

    returncode: int
    output: str
    marks: dict[tuple[str, str], float]
    first_load_waited_for_its_export: bool
    first_load_before_slow_export_ended: bool
    second_load_waited_for_its_export: bool
    most_at_once: int


@dataclass(frozen=True)
class LiveLogBuildTestCase:
    description: str
    expected_live_line: str
    expected_later_line: str


@dataclass(frozen=True)
class RollingWindowBuildTestCase:
    """A rolling-window model's rows after a first build and a rebuild, by days before today."""

    description: str
    lookback: str
    cursor_start_line: str
    cursor_start_days_ago: int
    expected_first_build: dict[int, int]
    expected_second_build: dict[int, int]


class PinnedClockBuild(NamedTuple):
    """One build of a pinned-clock case: its UTC clock, the seed value it loads and its command."""

    description: str
    day: int
    time: str
    seed_value: int
    command: tuple[str, ...]


@dataclass(frozen=True)
class PinnedClockRollingWindowTestCase:
    """A rolling-window model built at pinned clocks, and its values after each build."""

    description: str
    lookback: str
    options: str
    builds: tuple[PinnedClockBuild, ...]
    expected_rows: tuple[dict[int, int], ...]


@dataclass(frozen=True)
class WatermarkEndedPeriodsTestCase:
    """A watermark model built at pinned clocks from events through each clock, and its days."""

    description: str
    options: str
    cursor_start_day: int
    builds: tuple[PinnedClockBuild, ...]
    # Per build: (rows, value) loaded for each event day, keyed by days after day zero.
    expected_rows: tuple[dict[int, tuple[int, int]], ...]


@dataclass(frozen=True)
class RollingWindowPlanFailureTestCase:
    """A rolling-window model whose range the planner cannot resolve, and its build error."""

    description: str
    lookback: str
    expected_error: str


@dataclass(frozen=True)
class BatchWindowStep:
    """One build of a batch-window case: the rows it sees and the model's values after it."""

    description: str
    events: int
    command: tuple[str, ...]
    expected_exit_code: int
    expected_values: tuple[int, ...] | None


@dataclass(frozen=True)
class BatchWindowTestCase:
    """A rolling-window model whose output cursor is `output_ts`, built step by step."""

    description: str
    output_ts: str
    steps: tuple[BatchWindowStep, ...]
    expected_refusal: str = "[R012]"


@dataclass(frozen=True)
class TimeZoneBatchWindowTestCase:
    """A `TIMESTAMPTZ` rolling window with a row on each batch edge, built under `time_zone`."""

    description: str
    time_zone: str
    expected_values: tuple[int, ...] = (1, 2)


@dataclass(frozen=True)
class PartialRebuildStep:
    """One build of a partial-rebuild case: the model's value expression and the table after it."""

    description: str
    output_value: str
    expected_exit_code: int
    expected_values: tuple[int, ...] | None


@dataclass(frozen=True)
class PartialRebuildTestCase:
    """A rolling-window first build whose later batch fails, built again step by step."""

    description: str
    steps: tuple[PartialRebuildStep, ...]
    expected_failure: str = "Conversion Error"


@dataclass(frozen=True)
class ReplayWindowTestCase:
    """A cursor delete_insert model read by order day and replaced by delivery day, step by step."""

    description: str
    steps: tuple[BatchWindowStep, ...]
    expected_refusal: str = "[R012]"


@dataclass(frozen=True)
class FirstBuildWindowTestCase:
    """A cursor model read by order day, written with `cursor`, built step by step from empty."""

    description: str
    strategy: str
    cursor: str
    steps: tuple[BatchWindowStep, ...]
    promotion_mode: str = "staged"
    expected_refusal: tuple[str, ...] = ("[R012]",)


@dataclass(frozen=True)
class SnapshotValidityTypeTestCase:
    """A snapshot's strategy and updated_at type, and the types its validity columns must take."""

    description: str
    strategy_config: str
    updated_at_type: str
    expected_validity_types: tuple[str, str]


@dataclass(frozen=True)
class ReturningSnapshotKeyTestCase:
    """Builds of a hard-delete snapshot whose keys return, and a valid_from they must not take."""

    description: str
    rounds: tuple[str, ...]
    expected_stale_valid_from: str


@dataclass(frozen=True)
class PreservedTargetOwnTablesE2ETestCase:
    """A `preserve` target, the adapter it builds with, and where SQLBuild's own tables must go."""

    description: str
    target_lines: str
    adapter_source: str
    expected_own_schema: str


@dataclass(frozen=True)
class PreservedTargetOwnTablesRefusalE2ETestCase:
    """A `preserve` target with no schema for SQLBuild's own tables, and the S105 it must raise."""

    description: str
    target_lines: str
    adapter_source: str
    expected_error: str


@dataclass(frozen=True)
class UnplacedOwnTablesRefusalE2ETestCase:
    """A command writing SQLBuild's own tables on a target with no place for them."""

    description: str
    command: tuple[str, ...]
    expected_refused_tables: str


@dataclass(frozen=True)
class UnplacedOwnTablesRunE2ETestCase:
    """A command writing none of SQLBuild's own tables on a target with no place for them."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int


@dataclass(frozen=True)
class DeferClonePlacementRefusalE2ETestCase:
    """A defer-clone build into a target with no place for SQLBuild's own tables."""

    description: str
    live_target_lines: str
    adapter_source: str
    order_totals_header: str
    expected_error: str


@dataclass(frozen=True)
class SnowflakePreservedTargetRefusalE2ETestCase:
    """A Snowflake `preserve` target without a loader schema, and the S105 a query diff raises."""

    description: str
    target_lines: str
    expected_error: str


@dataclass(frozen=True)
class OwnTablesJanitorE2ETestCase:
    """A target whose schema names none, and how many schemas the janitor scans with it."""

    description: str
    target_lines: str
    expected_schemas_scanned: int


@dataclass(frozen=True)
class OwnTablesPlanFallbackE2ETestCase:
    """A plan selecting no model on a `preserve` target, and the schemas its state reads list."""

    description: str
    target_lines: str
    selection: str
    expected_listed_schemas: frozenset[str]


@dataclass(frozen=True)
class OwnTablesPruneE2ETestCase:
    """A target keeping cost history in its default schema, and the observations a janitor keeps."""

    description: str
    target_lines: str
    older_observations_sql: str
    expected_observations: int
    # Removed after the build, such as every model, leaving the janitor only own tables to prune.
    removed_after_build: str = "sql/unused"


@dataclass(frozen=True)
class FingerprintWriteFailureE2ETestCase:
    """Test case for a build whose fingerprint writes are refused for two models and a seed."""

    description: str
    setup_command: tuple[str, ...]
    failure_version: int
    expected_order_ids: list[tuple[int]]


@dataclass(frozen=True)
class TableContractTypesE2ETestCase:
    """An enforced table contract whose declared types the warehouse lists under other names."""

    description: str
    materialization: str
    declared_columns: str
    source_sql: str
    expected_returncode: int
    expected_output: str
    expected_downstream_tables: int


@dataclass(frozen=True)
class SnapshotNextVersionTestCase:
    """A snapshot whose first version starts away from the default, after a key changes."""

    description: str
    model: str
    expected_versions: tuple[object, ...]


@dataclass(frozen=True)
class AssetJoinE2ETestCase:
    """Test case for an asset reading two assets whose outcomes vary, built at `concurrency`."""

    description: str
    env: tuple[tuple[str, str], ...]
    concurrency: str
    build_fails: bool
    expected_calls: tuple[str, ...]
    expected_output: str
    expected_row: tuple[object, ...]


@dataclass(frozen=True)
class ReadSideFailureE2ETestCase:
    """Test case for a read-side asset failing under the assets and check that read it."""

    description: str
    command: tuple[str, ...]
    expected_calls: tuple[str, ...]
    expected_output: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...] = ()


@dataclass(frozen=True)
class FailedUpstreamSkipE2ETestCase:
    """A build where the variables in `env` fail or skip one node, selected by `selector`."""

    description: str
    round_trip: bool
    env: tuple[tuple[str, str], ...]
    selector: tuple[str, ...]
    expected_calls: tuple[str, ...]
    expected_reason: str
    build_fails: bool


@dataclass(frozen=True)
class FailedUpstreamControlE2ETestCase:
    """A build of the failed-upstream case where nothing fails."""

    description: str
    expected_calls: tuple[str, ...]


@dataclass(frozen=True)
class SoftSkippedLoadAuditE2ETestCase:
    """A first build of the audited round-trip failed-upstream case whose fetch skips softly."""

    description: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class RecalledSkipCauseE2ETestCase:
    """A failed-upstream build and, per skipped node, the upstream and root Recall names."""

    description: str
    env: tuple[tuple[str, str], ...]
    build_fails: bool
    expected_causes: dict[str, tuple[object, object]]


@dataclass(frozen=True)
class NodeKindRegistryTestCase:
    """Every node kind, each either downstream of a failure in a build or never so."""

    description: str
    expected_downstream: dict[str, str]
    expected_never_downstream: dict[str, str]


@dataclass(frozen=True)
class EveryKindSkipE2ETestCase:
    """A node of every kind downstream of a failure, none of which may run."""

    description: str
    expected_calls: tuple[str, ...]
    expected_skipped: tuple[tuple[str, str], ...]
    expected_load_line: str


@dataclass(frozen=True)
class MessagelessLoadFailureE2ETestCase:
    """A load whose run raises an exception with no message, which once recorded a success."""

    description: str
    raised: str
    expected_message: str


@dataclass(frozen=True)
class SlowSessionCloseE2ETestCase:
    """A load command whose load session is still closing as the command ends."""

    description: str
    command: str
    expected_line: str


@dataclass(frozen=True)
class NullMergeKeyBuildE2ETestCase:
    """Two builds of a merge model, with rows loaded between them."""

    description: str
    initial_rows: str
    loaded_rows: str
    expected_second_exit_code: int
    expected_second_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    second_command: tuple[str, ...] = ("--no-color", "build")


@dataclass(frozen=True)
class RepeatedUniqueKeyBuildE2ETestCase:
    """Two builds of an incremental model, with rows loaded between them."""

    description: str
    strategy: str
    initial_rows: str
    loaded_rows: str
    second_command: tuple[str, ...]
    expected_second_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RepeatedKeyFirstBuildE2ETestCase:
    """A keyed model's first build over source rows that repeat a key."""

    description: str
    strategy: str
    rows: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class RepeatedKeyRebuildE2ETestCase:
    """A keyed model rebuilt in full over its live table from source rows that repeat a key."""

    description: str
    promotion_mode: str
    expected_rows: tuple[tuple[int, int, int], ...] = ((1, 1, 450), (2, 2, 525))
    expected_totals: tuple[tuple[int, int], ...] = ((2, 975),)


@dataclass(frozen=True)
class RepeatedKeyNewestFirstBuildE2ETestCase:
    """A `newest_by` model's first build over source rows that repeat a key."""

    description: str
    strategy: str
    rows: str
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RepeatedKeyNewestPlacementE2ETestCase:
    """A merge model whose `newest_by` is set in its header, `[path_defaults]` or `[defaults]`."""

    description: str
    header: str
    settings: str
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RepeatedKeyEdgeCaseE2ETestCase:
    """A DuckShop edge case project and the rows its keyed and unkeyed models keep."""

    description: str
    edge_case: str
    expected_status: tuple[tuple[object, ...], ...]
    expected_sequence: tuple[tuple[object, ...], ...]
    expected_unkeyed_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RepeatedKeyScenarioE2ETestCase:
    """A scenario of the repeated-keys DuckShop edge case, run on the warehouse, and its summary."""

    description: str
    scenario: str
    expected_summary: str


@dataclass(frozen=True)
class RepeatedKeyScenarioRefusalE2ETestCase:
    """A keyed model whose scenario fixture repeats a key, and what the failing scenario reports."""

    description: str
    strategy: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DeclaredColumnOrderE2ETestCase:
    """An enforced contract declaring columns in another order than the model selects them."""

    description: str
    materialization: str
    model_sql: str
    # The built table's columns in order; empty when the build fails before creating it.
    expected_columns: tuple[str, ...]
    # Columns the warehouse source has beyond its three declared ones, as `, <expr> AS <name>`.
    extra_source_columns: str = ""
    # The contract's columns; empty for `ordered_at, order_id, amount`.
    declared_columns: str = ""
    # The source's declared columns as YAML; empty declares none, so compile can't name `SELECT *`.
    source_columns: str = DECLARED_ORDER_SOURCE_COLUMNS
    expected_returncode: int = 0
    expected_output: str = ""


@dataclass(frozen=True)
class DeclaredOrderChangeE2ETestCase:
    """A built model whose enforced contract then only reorders its declared columns."""

    description: str
    materialization: str
    reordered_columns: str
    # The second plan's action for the model.
    expected_action: str
    # The table's columns in order after the second build.
    expected_columns: tuple[str, ...]


@dataclass(frozen=True)
class FunctionTargetTemplateE2ETestCase:
    """A target schema template a function and a model both resolve, and where each lands."""

    description: str
    target_schema: str
    expected_function_schema: str
    expected_model_schema: str


@dataclass(frozen=True)
class ModelKeyAuditNamesE2ETestCase:
    """Rows for a model with two model-level unique audits, and which one fails."""

    description: str
    order_rows: str
    expected_failed_audits: tuple[str, ...]


@dataclass(frozen=True)
class UndescribedModelE2ETestCase:
    """A project's settings and extra files, and a text in the output of the build that refuses
    it."""

    description: str
    settings: str
    extra_files: dict[str, str]
    expected_output: str


@dataclass(frozen=True)
class LiteralTemplateE2ETestCase:
    """Descriptions holding `$${...}`, and the comments and source description one build stores."""

    description: str
    model_settings: str
    column_description: str
    source_description: str
    expected_comments: dict[str, object]
    expected_source_description: str


@dataclass(frozen=True)
class EnvironmentDescriptionE2ETestCase:
    """Descriptions, one reading an environment variable, and the error the build stops with."""

    description: str
    model_settings: str
    column_description: str
    source_description: str
    expected_message: str
    project_settings: str = ""


@dataclass(frozen=True)
class VariableLiteralTemplateE2ETestCase:
    """Vars and an environment value holding templates, and the SQL values and model comment one
    build stores."""

    description: str
    model_settings: str
    project_settings: str
    environment_value: str
    expected_rows: list[tuple[str, str]]
    expected_model_comment: str


@dataclass(frozen=True)
class WarehouseCommentsE2ETestCase:
    """A project's settings and the comments its relations carry after one build."""

    description: str
    settings: str
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class PartialColumnsCommentsE2ETestCase:
    """The comments tables carry when compile knows only part of their columns, after a first
    build and after an unchanged rebuild."""

    description: str
    expected_comments: dict[str, object]


@dataclass(frozen=True)
class KeptCommentsE2ETestCase:
    """An incremental model's edited description, and the comments before and after the edit."""

    description: str
    edited_description: str
    expected_unchanged_note: str
    expected_edited: dict[str, object]


@dataclass(frozen=True)
class CrossTableAuditGateE2ETestCase:
    """A build whose singular audit checks two tables that don't read each other."""

    description: str
    audit_severity: str
    unknown_customer_id: int
    expected_exit_code: int
    expected_tables: frozenset[str]
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class CrossTableAuditPlanE2ETestCase:
    """A plan of the cross-table audit edge case, and the gates it shows."""

    description: str
    plan_options: tuple[str, ...]
    expected_gate_shown: bool
    expected_json_gates: dict[str, list[str]]


@dataclass(frozen=True)
class DecimalWideningE2ETestCase:
    """An incremental decimal built from one value, then from another that may need more room."""

    description: str
    on_schema_change: str
    first_value: str
    second_value: str
    expected_exit_code: int
    expected_type: str
    expected_rows: tuple[tuple[object, ...], ...]
    columns_config: str = ""
    expected_fragment: str = ""
    second_columns_config: str = ""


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
class DuckDbDeclaredNullabilityModelTestCase:
    description: str
    settings: str
    model_sql: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_nullable: tuple[tuple[str, bool], ...]


@dataclass(frozen=True)
class TypedDateConstantE2ETestCase:
    """A date, timestamp or timestamptz constant that filters rows and lands as a typed column."""

    description: str
    constant_type: str
    value: str
    expected_type: str


@dataclass(frozen=True)
class SourceColumnDriftE2ETestCase:
    """A warehouse change to a built source table, and how the next build reports it."""

    description: str
    alter_sql: str
    expected_exit_code: int
    expected_error_count: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class UndeclaredSourceColumnsE2ETestCase:
    """Columns added to a built source's warehouse table, and the warnings plan and build give."""

    description: str
    alter_sql: str
    select: tuple[str, ...]
    expected_plan_warnings: tuple[dict[str, str], ...]


@dataclass(frozen=True)
class JobRetryBuildE2ETestCase:
    """A build whose model's pre-hook fails `failures` times before it succeeds."""

    description: str
    command: tuple[str, ...]
    failures: int
    expected_exit_code: int
    expected_attempts: int
    expected_retry_lines: tuple[str, ...]
    expected_built: tuple[bool, bool]
    """Whether `flaky_orders` and `order_totals` exist after the build."""
    hooks: str = "pre_hooks"
    """The model's hook list the failing hook is in."""


@dataclass(frozen=True)
class PythonJobRetryE2ETestCase:
    """A build of the flaky export job whose asset or check fails its first runs."""

    description: str
    command: tuple[str, ...]
    policy: str
    """The asset decorator's arguments, such as `retry=RetryPolicy(max_attempts=1)`."""
    asset_failures: int
    check_failures: int
    check_mode: str
    """`raise` or `fail`: how the check's early runs end."""
    expected_exit_code: int
    expected_runs: tuple[int, int]
    """How many times the asset and the check ran."""
    expected_output: tuple[str, ...] = ()


@dataclass(frozen=True)
class DuckDbEmptySinkE2ETestCase:
    """An empty model's sink replacing a DuckDB table that holds rows, and what it leaves."""

    description: str
    sink_entry: str
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckDbWidenedSinkE2ETestCase:
    """A sink appending DECIMAL(38,0) rows to a DuckDB table whose column is BIGINT, and what
    it leaves."""

    description: str
    # The project file's `[settings]` lines.
    project_settings: str
    sink_entry: str
    expected_exit_code: int
    expected_fragment: str
    expected_type: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckDbSinkCollisionE2ETestCase:
    """Two sinks compile accepts, a table the destination may already hold, and what they leave."""

    description: str
    existing: str
    expected_exit_code: int
    expected_fragment: str
    expected_tables: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckDbCheckedSinkE2ETestCase:
    """A sink with SQLLoad checks replacing a DuckDB table of five rows, and what it leaves."""

    description: str
    model_rows: str
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckDbExportedSinkE2ETestCase:
    """A sink delivering into a DuckDB table an exporter made, and what it leaves."""

    description: str
    sink_entry: str
    expected_exit_code: int
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]
    # The build's arguments after `sqb`.
    command: tuple[str, ...] = ("build",)


@dataclass(frozen=True)
class DuckDbWindowedSinkPlanE2ETestCase:
    """A sink entry planned under a cursor window, and what the plan says of it."""

    description: str
    sink_entry: str
    expected_fragment: str
    unexpected_fragment: str


@dataclass(frozen=True)
class DuckDbSinkE2ETestCase:
    """Builds of a DuckDB model whose sink delivers into a DuckDB file, and what the last leaves."""

    description: str
    destination: str
    sink_entry: str
    builds: tuple[tuple[str, ...], ...]
    expected_exit_codes: tuple[int, ...]
    expected_fragment: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckDbOwnFileSinkE2ETestCase:
    """A build of a sunk model and an independent one, its sink into the build's own file,
    named after the independent model's table so a delivery would replace it."""

    description: str
    write_strategy: str
    expected_fragment: str
    # The build file's tables after the build, as (schema, table).
    expected_tables: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class NumericProjectVarE2ETestCase:
    """A build of one table selecting numeric vars, and the column types and values it gets."""

    description: str
    vars_args: tuple[str, ...]
    # (column, warehouse type, value), in column order.
    expected_columns: tuple[tuple[str, str, object], ...]
    # Literals the compiled model must contain.
    expected_literals: tuple[str, ...]


@dataclass(frozen=True)
class ReservedWordModelsE2ETestCase:
    """Models named after reserved words beside an ordinary one, built twice."""

    description: str
    # Each model's plan reason after the first build: only the incremental step runs again.
    expected_plan_reasons: list[tuple[str, str]]
    expected_rows: dict[str, list[tuple[object, ...]]]
    expected_ordinary_statements: list[tuple[str, str]]
    expected_ordinary_fingerprint: tuple[str, str]


@dataclass(frozen=True)
class QuotedModelNamesE2ETestCase:
    """The quoted model names edge case, built, given a new order, rebuilt and fully refreshed."""

    description: str
    expected_rows: dict[str, list[tuple[object, ...]]]
    expected_relations: list[tuple[str]]


# The events the offset cursor_start fixture's second build reads, in UTC.
OFFSET_CURSOR_START_LATER_EVENTS: str = (
    "id,seen_at\n20,2026-12-24 05:00:00\n3,2026-12-24 07:00:00\n21,2026-12-24 07:30:00\n"
    "22,2026-12-24 09:00:00\n23,2026-12-24 11:00:00\n4,2026-12-24 20:00:00\n"
)


@dataclass(frozen=True)
class OffsetCursorStartE2ETestCase:
    """Two builds of the offset cursor_start edge case and each model's event IDs after them."""

    description: str
    expected_ids: dict[str, tuple[int, ...]]


@dataclass(frozen=True)
class DuckdbDateArithmeticE2ETestCase:
    description: str
    # The model the build writes and the SQL reading it back.
    model: str
    query: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class GroupingAndExtractE2ETestCase:
    description: str
    # The model the build writes and the SQL reading it back, in any row order.
    model: str
    query: str
    expected_rows: frozenset[tuple[object, ...]]


@dataclass(frozen=True)
class GroupingLineageE2ETestCase:
    description: str
    # The project file the edge case is compiled with, which names its adapter.
    project: str
    # `model.column` traced upstream, and the one input column and transform it comes from.
    column: str
    expected_trace: tuple[str, str]


@dataclass(frozen=True)
class DuckdbRelativeFilePathE2ETestCase:
    description: str
    model: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DuckdbKeptFilePathE2ETestCase:
    description: str
    edge_case: str
    command: tuple[str, ...]
    expected_rows: dict[str, tuple[tuple[object, ...], ...]]


@dataclass(frozen=True)
class DuckdbUnspliceableFilePathE2ETestCase:
    description: str
    expected_code: str
    expected_model: str


@dataclass(frozen=True)
class StoppedRetryE2ETestCase:
    description: str
    project: Callable[[str], tuple[dict[str, str], tuple[str, ...], str]]
    limits: str
    stop: Callable[[subprocess.Popen[str], Path], None]
    expected_exit_code: int
    expected_output: str


@dataclass(frozen=True)
class ReleasedIdentityE2ETestCase:
    """The released-identities project laid out as `project_file` plus `config_files`."""

    description: str
    project_file: str
    config_files: dict[str, str]
    # What `build --changed` says once the build stored every node's identity.
    expected_changed: str


@dataclass(frozen=True)
class SourcesFileLoadsE2ETestCase:
    """Two loads in one sources file, `orders` setting its own format over the shared one."""

    description: str
    orders_format: str
    expected_first_exit_code: int
    expected_first_tables: tuple[str, ...]
    expected_exit_code: int
    expected_results: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class LoadLayoutMoveE2ETestCase:
    """The same two loads written in the sources files `before`, then rewritten as `after`."""

    description: str
    before: dict[str, str]
    after: dict[str, str]
    expected_counts: tuple[int, int]


@dataclass(frozen=True)
class ProjectConfigFolderE2ETestCase:
    """A project written as one project file, then with some categories moved into `config/`."""

    description: str
    split_files: dict[str, str]
    expected_split_entries: tuple[str, ...]


@dataclass(frozen=True)
class ProjectConfigFolderEditE2ETestCase:
    """A split project whose folder file `path` is rewritten between two compiles."""

    description: str
    path: str
    edited: str
    expected_compiled_fragment: str


@dataclass(frozen=True)
class ProjectConfigFolderFailureE2ETestCase:
    """A split project whose folder files are refused, and the message naming where."""

    description: str
    project_file: str
    folder_files: dict[str, str]
    expected_message: str


@dataclass(frozen=True)
class ProjectConfigFolderRuleFindingE2ETestCase:
    """A project whose rules live in `config/rules/`, and where a stale entry's finding points."""

    description: str
    rules_files: dict[str, str]
    expected_finding: str
    expected_location: str


@dataclass(frozen=True)
class ProjectConfigFolderRecallE2ETestCase:
    """A project whose Recall connection is defined only in `config/connections.toml`."""

    description: str
    connections_file: str
    expected_store: str


@dataclass(frozen=True)
class ProjectConfigFolderEdgeCaseE2ETestCase:
    """The DuckShop edge case split into its config folder, and a table its dev build writes."""

    description: str
    query: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_prod_schema: str


@dataclass(frozen=True)
class DeferredLoadReadsE2ETestCase:
    """A dev build, not running the lake load, of models reading the load's table in prod."""

    description: str
    sources_file: str
    source_name: str
    # Edge-case files the project also needs, each mapped to the project path it is copied to.
    loader_files: dict[str, str]
    settings: str
    command: tuple[str, ...]
    expected_totals: tuple[int, int]
    expected_ids: tuple[int, ...]


@dataclass(frozen=True)
class LoadRunCursorE2ETestCase:
    """A build that runs the lake load from landed files, then builds the models reading it."""

    description: str
    targets: str
    expected_loaded: tuple[tuple[str, int], ...]
    expected_totals: tuple[int, int]
    expected_ids: tuple[int, ...]
