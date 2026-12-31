from __future__ import annotations

import signal
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

import pytest

from sqlbuild._native import CursorOverrides


@dataclass(frozen=True)
class SemanticFixTestCase:
    description: str
    sql: str
    expected_code: str
    dialect: str = "duckdb"
    expected_status: str = "applied"


@dataclass(frozen=True)
class VariedCompileFixtureTestCase:
    description: str
    model_count: int
    expected_exit_code: int


@dataclass(frozen=True)
class PreparedArtifactsCompileTestCase:
    description: str
    model_count: int
    staging_directory_factory: Callable[[Path], None]
    expected_exit_code: int = 0


@dataclass(frozen=True)
class BackgroundTestPlanningCompileTestCase:
    description: str
    compile_args: tuple[str, ...]
    rules_config: str
    prepare_project: Callable[..., None]
    max_prepared_models: int = 5000
    expected_background_plans: tuple[str, ...] = ("sqlbuild-tests",)


@dataclass(frozen=True)
class BackgroundTestPlanningFailureTestCase:
    description: str
    compile_args: tuple[str, ...]
    test_options: str
    patch_native_planner: Callable[..., None]
    expected_error_fragment: str


@dataclass(frozen=True)
class AbandonedStagingCompileTestCase:
    description: str
    model_count: int
    abandoned: tuple[str, ...]
    locked: tuple[str, ...]
    expected_remaining: tuple[str, ...]


@dataclass(frozen=True)
class CrossDeviceArtifactsCompileTestCase:
    description: str
    model_count: int
    expected_exit_code: int = 0


@dataclass(frozen=True)
class BoundProjectionCompileTestCase:
    description: str
    query_sql: str
    expected_rows: tuple[tuple[int | None, ...], ...]
    expected_edges: int
    output_contract: str = "order_id (type BIGINT, nullable false)"


@dataclass(frozen=True)
class AliasSourceCompileTestCase:
    """Lexical source shape exercised by an input-column precedence regression."""

    description: str
    query_prefix: str
    source_relation: str
    expected_edge_count: int


@dataclass(frozen=True)
class DerivedNativeCompileTestCase:
    """Expected compiled and executed output from the native query graph."""

    description: str
    query_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]
    expected_rows: tuple[tuple[int, ...], ...]


@dataclass(frozen=True)
class KeywordFunctionCompileTestCase:
    """Expected compile result for a DuckDB SQL keyword function query."""

    description: str
    query: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class StarExpansionCompileTestCase:
    """Expected diagnostics for a model reading a star over an inferred upstream."""

    description: str
    star_model_sql: str
    downstream_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class StarLineageCompileTestCase:
    """Expected compile-report lineage for a star over a derived table."""

    description: str
    star_model_sql: str
    expected_edge_count: int


@dataclass(frozen=True)
class SnapshotValidityCompileTestCase:
    """Expected diagnostics for a model reading a snapshot relation."""

    description: str
    snapshot_config: str
    downstream_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class CombinedCompilationTestCase:
    """Expected CLI behavior for schema-bound CTE compilation."""

    description: str
    projection: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class EarlyLintInputsTestCase:
    """Early SQL lint findings taken from the compile's expansion."""

    description: str
    expected_findings: tuple[tuple[str, str, int | None, int | None], ...]


@dataclass(frozen=True)
class RulesIntegrationTestCase:
    """One compiler-integrated Rules command expectation."""

    description: str
    expected_exit_code: int
    expected_code: str


@dataclass(frozen=True)
class EmptyRuleSelectionTestCase:
    """A compile that selects no rules, with the Rules configuration it still validates."""

    description: str
    configuration: str
    expected_exit_code: int
    expected_messages: tuple[str, ...]


@dataclass(frozen=True)
class CustomHostSplitIntegrationTestCase:
    """A compile whose custom rules run on several hosts and must match one host."""

    description: str
    model_count: int
    hosts: int
    expected_code: str


@dataclass(frozen=True)
class ProjectRuleScratchStateTestCase:
    """Project rules sharing module state that one fills, one reads and one empties."""

    description: str
    hosts: int
    expected_findings: tuple[tuple[str, str], ...]
    expected_launches: int


@dataclass(frozen=True)
class CustomHostFailureIntegrationTestCase:
    """A compile whose custom rule fails for some models while its hosts are split."""

    description: str
    model_count: int
    hosts: int
    failing_models: tuple[str, ...]
    expected_failing_model: str


@dataclass(frozen=True)
class CustomHostInterruptIntegrationTestCase:
    """A compile interrupted while split hosts run a slow custom rule."""

    description: str
    model_count: int
    hosts: int
    expected_host_launches: int


@dataclass(frozen=True)
class DollarQuotedLiteralBuildTestCase:
    """One model projection with dollar-quoted literals and its built rows."""

    description: str
    projection: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ImplicitAliasRuleIntegrationTestCase:
    """One model query and its expected unused-alias finding locations."""

    description: str
    query_sql: str
    expected_locations: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class NumericRangeDecisionIntegrationTestCase:
    """One numeric range or value-list predicate and its expected rule findings."""

    description: str
    predicate: str
    expected_findings: tuple[tuple[str, str], ...]
    expected_exit_code: int
    constants: str = ""


@dataclass(frozen=True)
class NamedValueDecisionIntegrationTestCase:
    """One predicate checked by the named string and date rules, and how it compiles."""

    description: str
    predicate: str
    expected_exit_code: int
    expected_findings: tuple[tuple[str, str], ...]
    expected_compiled_predicate: str
    expected_help_fragment: str = ""


@dataclass(frozen=True)
class NamedValueFixtureIntegrationTestCase:
    """One compile of the DuckShop named-value fixture, optionally with files replaced."""

    description: str
    replaced_files: dict[str, str]
    expected_findings: tuple[tuple[str, str, int, int], ...]


@dataclass(frozen=True)
class RuntimeTokenTestCase:
    description: str
    filename: str
    token: str
    expected_error: str


@dataclass(frozen=True)
class RulePassIntegrationTestCase:
    """One compiler-integrated Rules command expected to pass."""

    description: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class ExplicitContractOutputRuleIntegrationTestCase:
    """One explicit contract output Rule expectation through compile."""

    description: str
    query_sql: str
    expected_exit_code: int
    expected_rule_findings: int
    columns_sql: str = "order_id (type INTEGER)"


@dataclass(frozen=True)
class TypedContractRuleIntegrationTestCase:
    """One fully typed contract Rule expectation through compile."""

    description: str
    columns_sql: str
    expected_exit_code: int
    expected_contract_101_findings: int
    expected_contract_105_findings: int
    expected_contract_106_findings: int


@dataclass(frozen=True)
class DynamicPivotRulesIntegrationTestCase:
    description: str
    expected_valid_exit_code: int
    expected_invalid_exit_code: int
    expected_invalid_model_findings: int
    expected_invalid_sql_findings: int


@dataclass(frozen=True)
class SnowflakeCompileIntegrationTestCase:
    """One Snowflake SQL compatibility expectation through compile."""

    description: str
    query_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]
    expected_query_fragment: str


@dataclass(frozen=True)
class ContractNullabilityCompileIntegrationTestCase:
    """One contract nullability expectation through compile."""

    description: str
    column_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[str, ...]


@dataclass(frozen=True)
class ProjectDirectoryCompileIntegrationTestCase:
    """One project-directory normalization expectation through compile."""

    description: str
    expected_exit_code: int


@dataclass(frozen=True)
class FormatCompileIntegrationTestCase:
    """One format-to-compile compatibility expectation."""

    description: str
    expected_literal: str
    upstream_sql: str = (
        "SELECT CAST(1 AS INTEGER) AS order_id, CAST('new' AS VARCHAR) AS order_label\n"
    )
    selected_rules: str = '["SQLCLEAN021"]'


@dataclass(frozen=True)
class TrailingCommentFormatIntegrationTestCase:
    """A model body ending in comments that formatting must settle on in one run."""

    description: str
    body: str
    expected_body: str


@dataclass(frozen=True)
class AuthoredSpellingFormatIntegrationTestCase:
    """One authored function or operator spelling that formatting must keep."""

    description: str
    adapter: str
    authored_expression: str
    expected_expression: str


@dataclass(frozen=True)
class LayoutOnlyFormatIntegrationTestCase:
    """One adapter whose authored keywords, aliases and terminators formatting must keep."""

    description: str
    adapter: str
    expected_body: str


@dataclass(frozen=True)
class LineWidthWrapIntegrationTestCase:
    """One project line width and the wrapped model file formatting must produce."""

    description: str
    line_width: int
    authored_sql: str
    expected_sql: str


@dataclass(frozen=True)
class DollarQuoteFormatIntegrationTestCase:
    """One dollar-quoted literal whose quote state must not hide a later intrinsic call."""

    description: str
    literal: str
    expected_note: str


@dataclass(frozen=True)
class BacktickDialectFormatIntegrationTestCase:
    """One backtick-identifier adapter whose macro call must survive formatting."""

    description: str
    adapter: str
    expected_literal: str


@dataclass(frozen=True)
class DescriptionFormatIntegrationTestCase:
    """One description wrapping expectation through the real CLI and compiler."""

    description: str
    line_width: int
    authored_description: str
    expected_formatted_description: str


@dataclass(frozen=True)
class FormatSafetyIntegrationTestCase:
    """One format safety expectation through the real CLI."""

    description: str
    authored_sql: str
    expected_fault_code: str
    expected_exit_code: int


@dataclass(frozen=True)
class FormatterDeclineIntegrationTestCase:
    """One expected native formatter decline through the real CLI."""

    description: str
    adapter: str
    authored_body: str
    expected_exit_code: int
    expected_code: str
    expected_message: str


@dataclass(frozen=True)
class TypedNullFormatIntegrationTestCase:
    """One single-pass typed-null fixture formatting expectation."""

    description: str
    fixture_projection: str
    expected_literal: str
    expected_exit_code: int


@dataclass(frozen=True)
class CanonicalFixtureFormatIntegrationTestCase:
    """One post-native fixture simplification expectation."""

    description: str
    expected_retained_literal: str
    expected_removed_literal: str
    expected_exit_code: int


@dataclass(frozen=True)
class FromValuesFormatIntegrationTestCase:
    """One dialect expectation for an unparenthesized values relation."""

    description: str
    adapter: str
    expected_exit_code: int
    expected_literal: str


@dataclass(frozen=True)
class MixedFromValuesFormatIntegrationTestCase:
    """One positional values-relation preservation expectation."""

    description: str
    authored_query: str
    expected_parenthesized_literal: str
    expected_unparenthesized_literal: str
    expected_exit_code: int


@dataclass(frozen=True)
class FormatScopeIntegrationTestCase:
    """Expected CLI outcomes for the format selection contract."""

    description: str
    expected_exclude_exit: int
    expected_selected_model_exit: int
    expected_path_with_exclude_exit: int
    expected_exclude_path_exit: int


@dataclass(frozen=True)
class FormatDescriptionFaultIntegrationTestCase:
    """A missing description faults format check and write mode alike."""

    description: str
    authored_sql: str
    expected_exit_code: int
    expected_code: str
    expected_severity: str
    expected_formatted_sql: str


@dataclass(frozen=True)
class ContractCommandIntegrationTestCase:
    """One target-backed contract CLI expectation."""

    description: str
    expected_exit_code: int


@dataclass(frozen=True)
class LoadCommandIntegrationTestCase:
    description: str
    project_files: dict[str, str]
    expected_exit_code: int
    expected_rows: tuple[tuple[object, ...], ...]
    expected_stdout_fragment: str
    expected_stdout_fragments: tuple[str, ...] = ()
    expected_stdout_absent_fragments: tuple[str, ...] = ()
    expected_json_rows_loaded: int = 0
    select: tuple[str, ...] = ()
    cli_vars: dict[str, object] | None = None


@dataclass(frozen=True)
class LoadCommandSelectionErrorTestCase:
    description: str
    project_files: dict[str, str]
    select: tuple[str, ...]
    exclude: tuple[str, ...]
    expected_error_fragment: str


@dataclass(frozen=True)
class LoadCommandEmptySelectionTestCase:
    description: str
    project_files: dict[str, str]
    select: tuple[str, ...]
    exclude: tuple[str, ...]
    expected_exit_code: int
    expected_stdout_fragment: str
    expected_database_created: bool


@dataclass(frozen=True)
class LoadCommandConcurrencyTestCase:
    description: str
    project_files: dict[str, str]
    max_concurrency: int
    expected_json_asset_order: tuple[str, ...] = ()
    expected_connection_count: int = 0
    expected_source_order: tuple[str, ...] = ()


@dataclass(frozen=True)
class LoadCommandInferredColumnsTestCase:
    description: str
    project_files: dict[str, str]
    expected_row: tuple[object, ...]
    expected_column_types: dict[str, str]


@dataclass(frozen=True)
class LoadCommandMultipleYieldTestCase:
    description: str
    project_files: dict[str, str]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoadCommandBatchedYieldTestCase:
    description: str
    project_files: dict[str, str]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_column_types: dict[str, str]


@dataclass(frozen=True)
class LoadCommandBatchedRowsTestCase:
    description: str
    project_files: dict[str, str]
    select_sql: str
    table_name: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_column_types: dict[str, str]
    expected_rows_loaded: int
    # Rows per batch the current loader executor writes; 0 keeps its default.


@dataclass(frozen=True)
class LoadCommandLifecycleOrderTestCase:
    description: str
    project_files: dict[str, str]
    expected_lifecycle_sql_order: tuple[str, ...]


@dataclass(frozen=True)
class LoadCommandWriteStrategyTestCase:
    description: str
    project_files: dict[str, str]
    select_sql: str
    expected_rows: tuple[tuple[object, ...], ...]
    run_count: int = 2
    #: The cursor window each run after the first reads, as `--start-cursor-*` and `--end-cursor-*`.
    rerun_cursors: CursorOverrides | None = None


@dataclass(frozen=True)
class LoadCommandCursorNoneTestCase:
    description: str
    project_files: dict[str, str]
    select_sql: str
    expected_rows: tuple[tuple[object, ...], ...]
    run_count: int = 2
    setup_sql: tuple[str, ...] = ()


@dataclass(frozen=True)
class LoadCommandReloadContextTestCase:
    description: str
    project_files: dict[str, str]
    reload: bool
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoadCommandCursorOverrideContextTestCase:
    description: str
    project_files: dict[str, str]
    cursor_overrides: CursorOverrides | None
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class LoadCommandEmptyRowsTestCase:
    description: str
    project_files: dict[str, str]
    expected_column_types: dict[str, str]


@dataclass(frozen=True)
class LoadCommandFailureTestCase:
    description: str
    project_files: dict[str, str]
    expected_exit_code: int
    expected_stdout_fragment: str


@dataclass(frozen=True)
class LoadCommandFailureCleanupTestCase:
    description: str
    project_files: dict[str, str]
    setup_sql: tuple[str, ...] = ()
    target_select_sql: str = "SELECT NULL WHERE FALSE"
    expected_target_rows: tuple[tuple[object, ...], ...] = ()


@dataclass(frozen=True)
class BuildRunAutoLoadTestCase:
    description: str
    command: str
    expected_stdout_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SourceDeferralBuildTestCase:
    description: str
    command: str
    project_files: dict[str, str]
    defer_sources_to: str | None
    setup_sql: tuple[str, ...]
    expected_model_rows: tuple[tuple[object, ...], ...]
    expected_loaded_source_rows: tuple[tuple[object, ...], ...]
    expected_exit_code: int = 0


@dataclass(frozen=True)
class ManagedSourcePlanningErrorTestCase:
    description: str
    project_files: dict[str, str]
    expected_error_fragment: str
    defer_sources_to: str | None = None
    select: tuple[str, ...] = ("stg_orders",)


@dataclass(frozen=True)
class SourceDeferralNoErrorTestCase:
    description: str
    project_files: dict[str, str]
    setup_sql: tuple[str, ...]
    select: tuple[str, ...]
    result_sql: str
    expected_rows: tuple[tuple[object, ...], ...]
    expected_exit_code: int = 0
    defer_sources_to: str | None = None
    command: str = "build"
    load_sources: bool | None = None
    command_options: dict[str, object] = field(default_factory=dict)


@dataclass(frozen=True)
class SourceDeferralArtifactTestCase:
    description: str
    command: str
    project_files: dict[str, str]
    setup_sql: tuple[str, ...]
    select: tuple[str, ...]
    compiled_relative_paths: tuple[str, ...]
    runtime_relative_paths: tuple[str, ...]
    expected_sql_fragments: tuple[str, ...]
    unexpected_sql_fragments: tuple[str, ...] = ()
    defer_sources_to: str | None = None


@dataclass(frozen=True)
class BuildRunAutoLoadFlagTestCase:
    description: str
    command: str
    project_files: dict[str, str]
    args: tuple[str, ...]
    setup_sql: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_stdout_fragments: tuple[str, ...] = ()
    expected_stdout_absent_fragments: tuple[str, ...] = ()
    load_sources: bool | None = None


@dataclass(frozen=True)
class BuildRunAutoLoadSelectionTestCase:
    description: str
    args: tuple[str, ...]
    setup_sql: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
    expected_stdout_fragments: tuple[str, ...] = ()
    expected_stdout_absent_fragments: tuple[str, ...] = ()
    project_files: dict[str, str] | None = None
    result_table: str = "fact_orders"


@dataclass(frozen=True)
class BuildRunAutoLoadFailureTestCase:
    description: str
    project_files: dict[str, str]
    expected_exit_code: int
    expected_stdout_fragments: tuple[str, ...]
    expected_model_exists: bool


@dataclass(frozen=True)
class BuildRunAutoLoadJsonTestCase:
    description: str
    project_files: dict[str, str]
    expected_exit_code: int
    expected_source_asset: dict[str, object]


@dataclass(frozen=True)
class PlanAutoLoadOutputTestCase:
    description: str
    project_files: dict[str, str]
    load_sources: bool | None
    expected_stdout_fragments: tuple[str, ...]
    expected_stdout_absent_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class PlanAutoLoadJsonTestCase:
    description: str
    project_files: dict[str, str]
    load_sources: bool | None
    expected_source_loads: tuple[dict[str, object], ...]
    expected_selected_count: int
    expected_source_load_count: int


@dataclass(frozen=True)
class ExpectedBooleanTestCase:
    description: str
    expected_result: bool


@dataclass(frozen=True)
class ExpectedCountTestCase:
    description: str
    expected_count: int


@dataclass(frozen=True)
class ExpectedMessageTestCase:
    description: str
    expected_message: str


@dataclass(frozen=True)
class DenseCompileFixtureTestCase:
    description: str
    model_count: int
    expected_rule_misses: int
    expected_tail_lineage_edges: int


@dataclass(frozen=True)
class TargetRetentionViewsTestCase:
    description: str
    view_header: str
    expected_exit_code: int
    expected_fragment: str


@dataclass(frozen=True)
class RetentionDecreasePolicyTestCase:
    description: str
    target_lines: tuple[str, ...]
    build_flags: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str


@dataclass(frozen=True)
class TargetMaterializationRetentionTestCase:
    description: str
    target_lines: tuple[str, ...]
    expected_requested_days: frozenset[int]


@dataclass(frozen=True)
class RefusedRetentionTestCase:
    description: str
    # What end-of-build convergence raises.
    error: Exception
    expected_exit_code: int
    expected_fragment: str


@dataclass(frozen=True)
class DroppedRetentionConnectionTestCase:
    description: str
    # How many end-of-build retention attempts find the scheduler connection dropped.
    drops: int
    expected_exit_code: int
    expected_warning_codes: list[str]
    # The connection warnings logged, one per replaced connection.
    expected_replacements: list[str]


@dataclass(frozen=True)
class BuildTestPlanningTestCase:
    description: str
    build_flags: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str


@dataclass(frozen=True)
class FormatPathArgumentsIntegrationTestCase:
    """One `sqb format` invocation that names files directly."""

    description: str
    arguments: tuple[str, ...]
    expected_exit_code: int
    expected_formatted: tuple[str, ...]
    expected_unchanged: tuple[str, ...]
    expected_output_fragment: str


@dataclass(frozen=True)
class LeadingCteCommentFormatIntegrationTestCase:
    """One leading CTE comment that must survive formatting and compile."""

    description: str
    authored_sql: str
    expected_fragment: str


@dataclass(frozen=True)
class DroppedRelationRecoveryTestCase:
    """One model whose relation is dropped outside SQLBuild after a successful build."""

    description: str
    model_sql: str
    drop_sql: str
    expected_action: str
    expected_rows: tuple[tuple[object, ...], ...]
    settings_toml: str = ""
    stale_artifact_sql: str = "SELECT 1"


@dataclass(frozen=True)
class DroppedIncrementalFirstRunRangeTestCase:
    """One incremental model rebuilt from its configured start after an external drop."""

    description: str
    model_sql: str
    expected_start: str
    expected_end: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class DroppedSeedPlanTestCase:
    """One seed dropped outside SQLBuild after a successful build."""

    description: str
    model_sql: str
    expected_steady_reasons: dict[str, object]
    expected_dropped_reasons: dict[str, object]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class AbsentMicrobatchFullRefreshTestCase:
    """One full-refresh build of a microbatch model whose live target is absent."""

    description: str
    batch_concurrency: int
    setup_build_flags: tuple[str, ...]
    setup_drop_sql: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class SqlReadabilityTestCase:
    """One authored SQL readability contract case."""

    description: str
    sql: str
    expected_fault: bool
    rule_code: str = "SQLCLEAN041"


@dataclass(frozen=True)
class ExpressionMacroFormatTestCase:
    """An expression macro in one location, and the file formatting leaves on an adapter."""

    description: str
    macro_directory: str
    consumer_folders: tuple[str, ...]
    authored_macro: str
    expected_macro: str
    adapter: str = "snowflake"


@dataclass(frozen=True)
class FormatterSyntaxTestCase:
    """Authored constructs that must survive canonical layout formatting."""

    description: str
    sql: str
    expected_fragments: tuple[str, ...]
    macro_source: str = ""


@dataclass(frozen=True)
class UnicodeRuleLocationTestCase:
    """SQL rule diagnostics expressed in authored Unicode character coordinates."""

    description: str
    rule_code: str
    sql: str
    expected_anchors: tuple[str, ...]


@dataclass(frozen=True)
class SourceRebindingTestCase:
    """Expression-source inspection that must rebind downstream models only on new evidence."""

    description: str
    source_expression: str
    model_sql: str
    expected_exit_code: int
    expected_rebinding: bool
    expected_fragment: str = ""


@dataclass(frozen=True)
class DiscoveryWorkTestCase:
    """Commands that must discover a project with the same work as compile."""

    description: str
    command: tuple[str, ...]
    expected_exit_code: int
    expected_eager_output_column_scans: int


@dataclass(frozen=True)
class NativeAllocatorEntryTestCase:
    description: str
    entry_module: str
    inherited_environment: tuple[tuple[str, str], ...]
    expected_purge_delay: str


@dataclass(frozen=True)
class UnusedOutputDifferentialCase:
    """One SQLCLEAN042 CTE whose rows must survive `format --fix` unchanged."""

    description: str
    cte_sql: str
    reader_sql: str
    expected_statuses: tuple[str, ...]


@dataclass(frozen=True)
class WarmTargetTestCase:
    description: str
    compile_args: tuple[str, ...]
    expected_exit_code: int = 0
    expected_changed: tuple[str, ...] = ()
    expected_pruned: tuple[str, ...] = ("legacy", "empty")
    expected_link_kept: bool = True


@dataclass(frozen=True)
class WarmTargetEditTestCase:
    description: str
    edited_path: str
    edited_contents: str
    expected_changed: tuple[str, ...]
    expected_exit_code: int = 0


@dataclass(frozen=True)
class WarmTargetProjectConfigEditTestCase:
    description: str
    edited_project_config: str
    expected_edit_changed: tuple[str, ...] = ()
    expected_after_edit_changed: tuple[str, ...] = ()
    expected_exit_codes: tuple[int, int] = (0, 0)


@dataclass(frozen=True)
class RuleExceptionPolicyTestCase:
    """One Rule exception mechanism, compiled through the CLI."""

    description: str
    rules_toml: str
    directive: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...] = ()


@dataclass(frozen=True)
class FormatExceptionPolicyTestCase:
    """One exception-policy case read by `sqb format`."""

    description: str
    setting: str
    expected_exit_code: int
    expected_fragment: str
    expected_compile_fragment: str


@dataclass(frozen=True)
class RepeatedJsonParseTestCase:
    """One model body checked by SQLCLEAN045 through the CLI."""

    description: str
    adapter: str
    header: str
    sql: str
    expected_locations: tuple[tuple[int, int], ...]
    expected_detail: str = ""
    extra_files: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class CommandWarehouseCliTestCase:
    """One real CLI invocation and the only warehouse its Snowflake sessions may use."""

    description: str
    argv: tuple[str, ...]
    expected_warehouse: str
    warehouses_section: str = (
        'build_warehouse = "build"\n'
        'query_warehouse = "query"\n'
        "\n"
        "[targets.dev.warehouses]\n"
        'build = "BUILD_WH"\n'
        'query = "ADHOC_WH"\n'
    )
    local_config: str = ""


@dataclass(frozen=True)
class CommandWarehouseOutputTestCase:
    """One real CLI invocation and the warehouse report it must print."""

    description: str
    argv: tuple[str, ...]
    expected_fragments: tuple[str, ...]
    warehouses_section: str = (
        'build_warehouse = "build"\n'
        'query_warehouse = "query"\n'
        "\n"
        "[targets.dev.warehouses]\n"
        'build = "BUILD_WH"\n'
        'query = "ADHOC_WH"\n'
    )
    local_config: str = ""
    environment: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class CommandWarehouseDebugJsonTestCase:
    """One `sqb debug --json` invocation and the warehouse lines it must report."""

    description: str
    argv: tuple[str, ...]
    expected_lines: tuple[tuple[str, str, str], ...]


@dataclass(frozen=True)
class CommandWarehouseExitTestCase:
    """One real CLI invocation, its exit code, and the output it must print."""

    description: str
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_connect_calls: int = 0
    warehouses_section: str = (
        'build_warehouse = "build"\n'
        'query_warehouse = "query"\n'
        "\n"
        "[targets.dev.warehouses]\n"
        'build = "BUILD_WH"\n'
        'query = "ADHOC_WH"\n'
    )
    local_config: str = ""


@dataclass(frozen=True)
class StartupImportFootprintTestCase:
    """One fresh-process CLI invocation and the heavy modules it must not load."""

    description: str
    argv: tuple[str, ...]
    expected_exit_code: int
    forbidden_modules: tuple[str, ...]
    local_config: str = ""


@dataclass(frozen=True)
class ReusedCompileImportFootprintTestCase:
    """One reused compile in a fresh process and the compile modules it must not load."""

    description: str
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_reuse_message: str
    forbidden_modules: tuple[str, ...]


@dataclass(frozen=True)
class DefaultConnectionCliTestCase:
    """One CLI command against a project whose target does not set connection."""

    description: str
    project_toml: str
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]
    expected_order_rows: tuple[tuple[object, ...], ...] | None = None


@dataclass(frozen=True)
class LocalOverrideCliTestCase:
    """One build whose target, vars and connection the local file and CLI override."""

    description: str
    local_toml: str
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_database: str
    expected_schema: str
    expected_order_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class InferredFreshnessCliTestCase:
    """One source whose freshness strategy and type come from its declaration."""

    description: str
    sources_yaml: str
    expected_sources: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class BuildManifestTestCase:
    """One real `sqb build --manifest` run and the manifest nodes it must publish."""

    description: str
    model_count: int
    expected_test_type: str


@dataclass(frozen=True)
class SqlRuleCacheSequenceTestCase:
    """Compiles after each `(project toml, model SQL)` step and the cache counts each reports."""

    description: str
    steps: tuple[tuple[str, str], ...]
    expected_hits_and_misses: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class PerformanceRulesIntegrationTestCase:
    """One compile of the DuckShop performance-rules fixture, optionally with one model added."""

    description: str
    extra_models: dict[str, str]
    expected_findings: tuple[tuple[str, str, int, int], ...]


@dataclass(frozen=True)
class NamedSelectorIntegrationTestCase:
    """One compile of the DuckShop named-selector fixture under a `[rules]` table."""

    description: str
    rules_toml: str
    expected_exit_code: int
    expected_findings: tuple[tuple[str, str | None, int | None, int | None], ...]
    expected_text: str = ""


@dataclass(frozen=True)
class PythonRulesIntegrationTestCase:
    """One compile of a DuckShop Python-rules fixture under a `[rules]` table."""

    description: str
    fixture: str
    rules_toml: str
    expected_exit_code: int
    expected_findings: tuple[tuple[str, str | None, int | None, int | None], ...]
    expected_text: str = ""


@dataclass(frozen=True)
class PythonRuleCacheSequenceTestCase:
    """Compiles after each `(project toml, alert hook source)` step, with each step's cache counts
    and whether a Python rules cache exists afterwards."""

    description: str
    steps: tuple[tuple[str, str], ...]
    expected_hits_and_misses: tuple[tuple[int, int], ...]
    expected_python_cache: tuple[bool, ...]


@dataclass(frozen=True)
class CustomRuleCacheSequenceTestCase:
    """Compiles after each `(rule source, model SQL)` step and the cache counts each reports."""

    description: str
    steps: tuple[tuple[str, str], ...]
    expected_hits_and_misses: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class ProviderAnnotationToleranceTestCase:
    description: str
    annotation: str
    expected_exit_code: int
    expected_annotation_class_name: str | None


@dataclass(frozen=True)
class FirstModelErrorTestCase:
    """Model files in path order and the one error compile reports for them."""

    description: str
    models: dict[str, str]
    expected_message: str


@dataclass(frozen=True)
class HeaderColumnAuditBuildTestCase:
    """Accepted values of a second model and whether its audits pass in DuckDB."""

    description: str
    accepted_values: str
    expected_exit_code: int
    expected_failed_models: tuple[str, ...]


@dataclass(frozen=True)
class TemplatedHeaderDiagnosticsTestCase:
    """A second model's templated column and where the first model's diagnostic points."""

    description: str
    amount_type: str
    amount_description: str
    expected_location: dict[str, object]


@dataclass(frozen=True)
class CustomRuleSurfaceTestCase:
    """Compiles after each `{path: contents}` edit with rules reading every public fact."""

    description: str
    project_files: dict[str, str]
    edits: tuple[dict[str, str], ...]
    expected_messages: tuple[str, ...]
    expected_hits_and_misses: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class CustomHostOutcomeTestCase:
    """A compile whose custom rule reads facts, then fails, exits its host, or finishes slowly."""

    description: str
    rule_body: str
    expected_exit_code: int
    expected_messages: tuple[str, ...]


@dataclass(frozen=True)
class TypedConfigReadsTestCase:
    """Config keys planning never reads, added to every model of a planned project."""

    description: str
    unread_keys: str
    expected_same_reads: bool


@dataclass(frozen=True)
class FormatCacheReuseTestCase:
    """A second `format --check` of an unchanged project and the work its cache saves."""

    description: str
    arguments: tuple[str, ...]
    expected_hits: int
    expected_misses: int
    expected_formatted_files: int


@dataclass(frozen=True)
class FormatCacheInvalidationTestCase:
    """A change after a clean `format --check` and the files the next check formats again."""

    description: str
    change: Callable[[Path, pytest.MonkeyPatch], None]
    expected_hits: int
    expected_misses: int
    expected_exit_code: int
    expected_recheck_hits: int
    expected_output_fragment: str = ""


@dataclass(frozen=True)
class FormatCacheFaultTestCase:
    """A file whose remaining fault keeps it out of the format result cache."""

    description: str
    removed_text: str
    expected_code: str
    expected_hits: int
    expected_misses: int


@dataclass(frozen=True)
class FormatWriteFailureTestCase:
    """A write that fails part-way through a format run and which files it replaced."""

    description: str
    directories: tuple[str, ...]
    locked_directory: str
    expected_replaced: tuple[bool, ...]
    expected_error: type[BaseException]
    expected_status: str


@dataclass(frozen=True)
class SetOperationStarRuleTestCase:
    """A model whose set-operation branches select a star and the findings they must raise."""

    description: str
    model_sql: str
    expected_codes: tuple[str, ...]
    expected_distinct_lines: int


@dataclass(frozen=True)
class CompiledViewFallbacksTestCase:
    """One command run over a natively compiled project."""

    description: str
    write_project: Callable[[Path], None]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_fallbacks: int


@dataclass(frozen=True)
class EnumLiteralCompileTestCase:
    description: str
    model_sql: str
    expected_exit_code: int
    expected_diagnostics: tuple[tuple[str, str, int | None], ...]
    contract: str = "enforced"


@dataclass(frozen=True)
class PreservedTargetAuditTestCase:
    description: str
    target_toml: str
    expected_history_schema: str


@dataclass(frozen=True)
class MacroSlotQualificationTestCase:
    description: str
    files: dict[str, str]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    absent_fragments: tuple[str, ...]


@dataclass(frozen=True)
class FailedCompileArtifactsTestCase:
    description: str
    open_orders_model: str
    expected_failed_files: tuple[str, ...]
    expected_failed_head: tuple[str, ...]
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class ErrorCompileEditsTestCase:
    description: str
    failing_selects: tuple[str, ...]
    fixed_select: str
    expected_failed_fragment: bytes


@dataclass(frozen=True)
class StoppedErrorWriteTestCase:
    description: str
    added_model: str
    blocked_output: str
    expected_failed_output: str


@dataclass(frozen=True)
class FailingFixCompileTestCase:
    description: str
    failing_select: str
    fix_select: str
    downstream_model: str
    expected_exit_codes: tuple[int, ...]
    expected_failed_fragment: bytes


@dataclass(frozen=True)
class RuleFailureArtifactsTestCase:
    description: str
    open_orders_sql: str
    expected_exit_code: int
    expected_compiled: dict[str, bytes]
    expected_failed: dict[str, bytes]
    # Where the compile wrote the manifest it was asked for; target/manifest.json always keeps
    # the last passing compile's.
    expected_manifest: str
    expected_output_fragment: str


@dataclass(frozen=True)
class RuleFailureSequenceTestCase:
    description: str
    environment: dict[str, str]
    extra_args: tuple[str, ...]
    expected_rewarm_reused: bool
    expected_minimum_verified_deltas: int


@dataclass(frozen=True)
class RuleFailureStaleArtifactTestCase:
    description: str
    environment: dict[str, str]
    extra_args: tuple[str, ...]
    expected_after_failure_fragment: str


@dataclass(frozen=True)
class SignalledScenarioTestCase:
    description: str
    sent_signal: signal.Signals
    run_on: str
    expected_exit_code: int
    expected_last_line: str


@dataclass(frozen=True)
class RuleFailureManifestTestCase:
    description: str
    first_sql: str
    expected_first_exit_code: int
    # Files under target/ an interrupted compile left behind, written before the failing compile.
    left_behind: dict[str, str]
    expected_artifacts: dict[str, object]


@dataclass(frozen=True)
class SensorImportTestCase:
    description: str
    command: str
    expected_exit_code: int = 1


@dataclass(frozen=True)
class JobSelectorBuildTestCase:
    description: str
    build_args: tuple[str, ...]
    expected_exit_code: int
    expected_tables: frozenset[str]
    expected_fragment: str = ""


RUN_RECORD_PROJECT_HEAD: str = (
    'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "demo.duckdb"\n\n[targets.dev]\n'
)


@dataclass(frozen=True)
class RunRecordTestCase:
    description: str
    build_args: tuple[str, ...]
    expected_exit_code: int
    # Each row as (phase, command, select_json, named_jobs_json, var_keys_json, status, counts).
    expected_rows: list[tuple[str, str, str, str, str, str | None, str | None]]
    settings: str = ""
    expected_host_recorded: bool = True
    project_head: str = RUN_RECORD_PROJECT_HEAD
    extra_files: tuple[tuple[str, str], ...] = ()
    expected_target_name: str | None = "dev"


@dataclass(frozen=True)
class RunRecordFailureTestCase:
    description: str
    warehouse_setup: str
    expected_exit_code: int
    expected_warning: str
    expected_tables: frozenset[str]


@dataclass(frozen=True)
class InterruptedRunRecordTestCase:
    description: str
    expected_tables: frozenset[str]


@dataclass(frozen=True)
class SignalledRunRecordTestCase:
    description: str
    # The warehouse-user SQL that keeps the started row's insert running until it is cancelled.
    blocking_warehouse_user_sql: str
    signal_after_seconds: float
    max_stop_seconds: float
    expected_tables: frozenset[str]


@dataclass(frozen=True)
class RecalledRunRecordTestCase:
    description: str
    build_args: tuple[str, ...]
    # How many of the build's recalled statements insert into the runs table.
    expected_run_inserts: int


@dataclass(frozen=True)
class KilledRunRecordTestCase:
    description: str
    expected_phases: list[str]


@dataclass(frozen=True)
class SeedRunRecordTestCase:
    description: str
    # Each row as (phase, command, select_json, named_jobs_json, var_keys_json, status, counts).
    expected_rows: list[tuple[str, str, str, str, str, str | None, str | None]]


@dataclass(frozen=True)
class RunRecordSchemasTestCase:
    description: str
    command_args: tuple[str, ...]
    settings: str
    warehouse_setup: str
    expected_exit_code: int
    # The phases each schema's runs table holds, oldest first.
    expected_phases: dict[str, list[str]]
    expected_absent_schemas: frozenset[str]
    expected_warnings: tuple[str, ...]
    expected_finished_status: str = "succeeded"


@dataclass(frozen=True)
class CalledFunctionsTestCase:
    """Builds run first, then one command, and what its output names."""

    description: str
    earlier_builds: tuple[tuple[str, ...], ...]
    command_args: tuple[str, ...]
    expected_exit_code: int
    expected_present: tuple[str, ...]
    expected_absent: tuple[str, ...]


@dataclass(frozen=True)
class ConnectionFunctionsTestCase:
    """One command on a project whose Python function the adapter keeps per connection, or not."""

    description: str
    persists_python_functions: bool
    earlier_builds: tuple[tuple[str, ...], ...]
    command_args: tuple[str, ...]
    expected_exit_code: int
    expected_present: tuple[str, ...]
    expected_absent: tuple[str, ...]


@dataclass(frozen=True)
class BuildFunctionsLevelTestCase:
    """Where `build_functions` is set, the jobs, earlier builds, a command, and what it shows."""

    description: str
    target_settings: dict[str, str]
    settings: str
    jobs: dict[str, str]
    earlier_builds: tuple[tuple[str, ...], ...]
    command_args: tuple[str, ...]
    expected_exit_code: int
    expected_present: tuple[str, ...]
    expected_absent: tuple[str, ...]


@dataclass(frozen=True)
class RunTestsLevelTestCase:
    """Where `run_tests` is set, a command, and what its output shows about SQL unit tests."""

    description: str
    target_settings: dict[str, str]
    settings: str
    command_args: tuple[str, ...]
    expected_present: tuple[str, ...]
    expected_absent: tuple[str, ...]
    local_settings: str = ""


@dataclass(frozen=True)
class JobSettingsBuildTestCase:
    description: str
    build_args: tuple[str, ...]
    expected_amount: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class JobVarsMergeTestCase:
    description: str
    build_args: tuple[str, ...]
    expected_row: tuple[int, str]


@dataclass(frozen=True)
class JobSettingsConflictTestCase:
    description: str
    command_args: tuple[str, ...]
    expected_fragment: str
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class JobFullRefreshTestCase:
    description: str
    build_args: tuple[str, ...]
    expected_counts: tuple[tuple[int, int], ...]


@dataclass(frozen=True)
class JobConcurrencyTestCase:
    description: str
    build_args: tuple[str, ...]
    job_nodes: tuple[str, ...]
    build_nodes: tuple[str, ...]
    expected_job_peak: int
    expected_least_build_peak: int
    # SQLBUILD_CONCURRENCY for the build; empty leaves it unset.
    environment_concurrency: str = ""


@dataclass(frozen=True)
class JobOutputTestCase:
    description: str
    command_args: tuple[str, ...]
    expected_exit_code: int
    expected_present: tuple[str, ...]
    expected_absent: tuple[str, ...]
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class JobWarehouseSwitchTestCase:
    """A build naming jobs, and the warehouses its connections switch to after connecting."""

    description: str
    argv: tuple[str, ...]
    expected_connect_warehouses: frozenset[str]
    expected_switches: tuple[str, ...]
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class JobWarehouseOutputTestCase:
    """A command naming jobs with warehouses, its exit code and what its output says."""

    description: str
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_fragment: str
    extra_files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class ModelWarehouseChangeTestCase:
    """A built DuckDB view whose header changes, and the reason the next plan gives it."""

    description: str
    edited_header: str
    expected_reason: str


@dataclass(frozen=True)
class JobFlagParityTestCase:
    """A single named job's run, and the global flags its node settings used to be."""

    description: str
    job_args: tuple[str, ...]
    flag_plan_args: tuple[str, ...]
    flag_build_args: tuple[str, ...]
    expected_function_reasons: tuple[tuple[str, str], ...]
    expected_full_refresh_counts: tuple[str, ...]
    expected_exit_code: int


@dataclass(frozen=True)
class DynamicRefreshWarehouseTestCase:
    """A build of a dynamic model through jobs, and the warehouse its refreshes are given."""

    description: str
    argv: tuple[str, ...]
    expected_refresh_warehouses: tuple[str, ...]


@dataclass(frozen=True)
class ExpansionBoundaryTestCase:
    """A project whose model splices text beside its own, and the rows a build gives."""

    description: str
    model_sql: str
    expected_rows: tuple[tuple[object, ...], ...]
    model_config: str = ""
    files: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class CursorBoundaryTestCase:
    description: str
    start: str
    expected_sql: str


@dataclass(frozen=True)
class IgnoredCancelTestCase:
    description: str
    sent_signal: signal.Signals
    expected_exit_code: int
    expected_line: str
    expected_within_seconds: float
    adapter: str = "duckdb"


@dataclass(frozen=True)
class InterruptedCommandTestCase:
    description: str
    command: tuple[str, ...]
    # What the adapter's connect runs before it opens the connection.
    connect: str
    # What the terminal shows once the command waits.
    waiting: str
    expected_line: str
    settle_seconds: float = 0.3
    presses: int = 1
    files: dict[str, str] = field(default_factory=dict)
    # The forced exit's own worst case is its 0.6 s grace plus two 1 s joins.
    expected_within_seconds: float = 3.0


@dataclass(frozen=True)
class HungSetupCancelTestCase:
    description: str
    sent_signal: signal.Signals
    expected_exit_code: int
    expected_within_seconds: float


@dataclass(frozen=True)
class SinkAbandonedStepTestCase:
    description: str
    parameters: str
    step_body: str
    started_markers: tuple[str, ...]
    started_lines: tuple[str, ...]
    sent_signal: signal.Signals
    expected_exit_code: int


@dataclass(frozen=True)
class SinkNormalRunTestCase:
    description: str
    expected_last_line: str


@dataclass(frozen=True)
class MidSubmitCancelTestCase:
    description: str
    sent_signal: signal.Signals
    expected_exit_code: int
    expected_notice: str


@dataclass(frozen=True)
class RunSelectorPlanTestCase:
    description: str
    # The plan's selectors; `{run}` is the failed run's ID, `{prefix}` its first 8 characters.
    selectors: tuple[str, ...]
    expected_models: list[str]
    expected_audits: list[str]


@dataclass(frozen=True)
class InheritedRunSettingsTestCase:
    description: str
    # The rebuild's arguments after `build`; `{run}` is the first build's ID.
    arguments: tuple[str, ...]
    expected_day: int


@dataclass(frozen=True)
class PastRunCommandTestCase:
    description: str
    # The command after the project options; `{run}` is the ID of a build of `prod` with `day` 7.
    arguments: tuple[str, ...]
    expected_settings: dict[str, object]


@dataclass(frozen=True)
class InheritedWindowRebuildTestCase:
    description: str
    # The backfill's cursor flags, which the rebuild of its failures takes from the run.
    window: tuple[str, ...]
    expected_flag: int


@dataclass(frozen=True)
class RecordedSettingsTestCase:
    description: str
    # The command after `sqb --project-dir <project>`.
    command: tuple[str, ...]
    expected_settings: list[str | None]


@dataclass(frozen=True)
class UnrecordedRunSettingsTestCase:
    description: str
    # The project's Recall settings.
    recall_toml: str
    # The refusal, after the run's ID.
    expected_error: str


@dataclass(frozen=True)
class AuditSelectorRefusalTestCase:
    description: str
    # The command after the project options, on a project whose clone may copy `prod` into `dev`.
    arguments: tuple[str, ...]
    expected_error: str


@dataclass(frozen=True)
class RunSelectorRefusalTestCase:
    description: str
    # The plan's selectors; `{short}` is the failed run's first 7 characters.
    selectors: tuple[str, ...]
    expected_error: str


@dataclass(frozen=True)
class NotRunAuditTestCase:
    description: str
    # Builds run first, each as its sqb arguments, to put reads in the target.
    setup: tuple[tuple[str, ...], ...]
    command: tuple[str, ...]
    expected_exit_code: int
    expected_texts: tuple[str, ...]
    expected_absent: tuple[str, ...] = ()


@dataclass(frozen=True)
class AttachedDatabaseIncrementalTestCase:
    """A project whose models build into the target database and an attached one."""

    description: str
    model_files: tuple[tuple[str, str], ...]
    expected_relation: str
    expected_rows: tuple[tuple[object, ...], ...]
    attached_setup_sql: str = "SELECT 1"
    target_setup_sql: str = "SELECT 1"
    source_files: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class FirstBuildOverExistingTestCase:
    """An incremental the plan wrongly sees as new while its table exists."""

    description: str
    hidden_relation: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class InvalidWorkJobTestCase:
    description: str
    # Job and group files written beside the project's models.
    files: dict[str, str]
    # Each fragment the failed compile's output names.
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class GroupOverlapTestCase:
    description: str
    # The group file the project compiles with.
    group: str
    # The lines of the D017 error, each node with its members and their selector terms.
    expected_lines: tuple[str, ...]


@dataclass(frozen=True)
class MemoryTargetBuildsTestCase:
    description: str
    # Flags of each build run in turn in one process, each followed by a JSON plan.
    builds: tuple[tuple[str, ...], ...]
    # The plan reason of every model after each build.
    expected_reasons: dict[str, str]


@dataclass(frozen=True)
class MissingDuckDbDatabaseTestCase:
    description: str
    # The `[connections.local]` table's body.
    connection_toml: str
    # Each fragment the failed build's output names.
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SeparateMemoryProjectsTestCase:
    description: str
    # The plan reason of every model of a second `:memory:` project after the first one builds.
    expected_reasons: dict[str, str]


@dataclass(frozen=True)
class MemoryTargetsTestCase:
    description: str
    # The project's targets: `dev` builds, then `ci` plans in the same process.
    targets_toml: str
    # The plan reason of every model of `ci` after `dev` builds.
    expected_reasons: dict[str, str]


@dataclass(frozen=True)
class MemoryReviewTestCase:
    description: str
    # The branch edit the review builds and compares.
    edited_files: dict[str, str]
    expected_exit_code: int
    expected_status: str
    expected_node_statuses: dict[str, str]


@dataclass(frozen=True)
class InvocationQueryTagsTestCase:
    description: str
    argv: tuple[str, ...]
    # The tags every statement of the invocation names, whichever resource it belongs to.
    expected_invocation_tags: dict[str, str]
    # The models whose own statements name them as their resource.
    expected_resources: frozenset[str]


@dataclass(frozen=True)
class UserQueryTagTestCase:
    description: str
    # Each model's `query_tag` header value, by model name.
    model_tags: dict[str, str]
    # A job selecting orders with this `query_tag` in its [settings], when given.
    job_tag: str | None
    argv: tuple[str, ...]
    # The `user` text each model's statements carry; None for none.
    expected_users: dict[str, str | None]


@dataclass(frozen=True)
class BigQueryQueryTagCompileTestCase:
    description: str
    query_tag: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class VariableValueCliTestCase:
    """One build whose variables come from the project, local file, target or CLI."""

    description: str
    local_toml: str
    argv: tuple[str, ...]
    expected_order_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RejectedVariableValueCliTestCase:
    """One build whose variable layer sets a date or time."""

    description: str
    project_toml_tail: str
    local_toml: str
    expected_message: str


@dataclass(frozen=True)
class DeclaredVariableCliTestCase:
    """One build of a project that declares a variable, with its value set by one layer."""

    description: str
    declaration: str
    local_toml: str
    argv: tuple[str, ...]
    expected_schema: str
    expected_order_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class EnvironmentVariableCliTestCase:
    """One build whose declared variable takes its value from an environment variable."""

    description: str
    declaration: str
    environment_value: str
    expected_order_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RejectedEnvironmentVariableCliTestCase:
    """One build whose environment variable gives a value its declaration refuses."""

    description: str
    declaration: str
    environment_value: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class RejectedDeclaredVariableCliTestCase:
    """One build that fails on a declaration or on a value outside its allowed values."""

    description: str
    declaration: str
    local_toml: str
    argv: tuple[str, ...]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SinkBuildTestCase:
    """One build of a project with model sinks: what each sink's row says, and the exit code."""

    description: str
    models: dict[str, str]
    setup_argv: tuple[tuple[str, ...], ...]
    hidden_relations: tuple[str, ...]
    argv: tuple[str, ...]
    expected_exit_code: int
    expected_patterns: tuple[str, ...]
    # The project folder the sink delivers under; `blocked` is a file, which fails the delivery.
    root: str = "delivered"


@dataclass(frozen=True)
class SinkBuildJsonTestCase:
    """One `build --json` of a project with model sinks and each sink asset's outcome."""

    description: str
    models: dict[str, str]
    argv: tuple[str, ...]
    expected_sinks: dict[str, tuple[object, ...]]


@dataclass(frozen=True)
class SinkIntegrationTestCase:
    """One build of a project with a model sink that writes integration results."""

    description: str
    models: dict[str, str]
    argv: tuple[str, ...]
    expected_resource_ids: tuple[str, ...]


@dataclass(frozen=True)
class SinkReloadTestCase:
    """One build of a model with a sink, and whether SQLLoad is asked to reload its destination."""

    description: str
    models: dict[str, str]
    argv: tuple[str, ...]
    expected_reloads: tuple[bool, ...]


@dataclass(frozen=True)
class SinkCancelTestCase:
    """A sink delivered once, then cancelled as the next build starts delivering it."""

    description: str
    models: dict[str, str]
    argv: tuple[str, ...]
    expected_fragment: str


@dataclass(frozen=True)
class SinkHistoryTestCase:
    """One build delivering a sink: its node result row and the rows its destination holds."""

    description: str
    models: dict[str, str]
    argv: tuple[str, ...]
    expected_results: list[tuple[str, str, str]]
    expected_rows: list[tuple[int]]


@dataclass(frozen=True)
class SharedProjectBuildsTestCase:
    """Builds with disjoint selections started together after one build left compiled files."""

    description: str
    stale_models: int
    together: tuple[str, ...]
    rounds: int
    expected_exit_codes: tuple[int, ...]


@dataclass(frozen=True)
class RelativeFilePathTestCase:
    description: str
    model_sql: str
    expected_origins: tuple[str, ...]


@dataclass(frozen=True)
class UnspliceableFilePathTestCase:
    description: str
    model_sql: str
    expected_refused: str


@dataclass(frozen=True)
class RelativeFileQueryTestCase:
    description: str
    sql: str
    expected_origin: str
    expected_absent_origin: str


@dataclass(frozen=True)
class SearchedFilePathTestCase:
    description: str
    model_sql: str
    expected_origins: tuple[str, ...]


@dataclass(frozen=True)
class DbtProfileFilePathTestCase:
    description: str
    profile_settings: str
    model_sql: str
    expected_origins: tuple[str, ...]


@dataclass(frozen=True)
class RelativeFileCompileNoteTestCase:
    description: str
    model_sql: str
    expected_note: bool
