//! Project configuration file names, keys and the vocabularies their values come from.

pub(crate) const LOCAL_CONFIG_FILENAME: &str = "sqlbuild_local.toml";
pub(crate) const LEGACY_PROJECT_CONFIG_FILENAME: &str = "sqlbuild_project.yml";
pub(crate) const LEGACY_LOCAL_CONFIG_FILENAME: &str = "sqlbuild_local.yml";
pub(crate) const SQL_ANALYSIS_KEY: &str = "sql_analysis";
pub(crate) const LEGACY_SQL_VALIDATION_KEY: &str = "sql_validation";
pub(crate) const CHECK_DECLARED_COLUMNS_KEY: &str = "check_declared_columns";
/// The deprecated alias of `check_declared_columns`.
pub(crate) const LEGACY_COLUMN_CONTRACT_MODE_KEY: &str = "column_contract_mode";
pub(crate) const REQUIRE_SQL_ANALYSIS_KEY: &str = "require_sql_analysis";
pub(crate) const ALLOW_WAREHOUSE_ROUND_TRIPS_KEY: &str = "allow_warehouse_round_trips";
/// Whether builds write model, seed and snapshot descriptions to the warehouse as comments.
pub(crate) const WAREHOUSE_COMMENTS_KEY: &str = "warehouse_comments";
/// Whether every named resource must have a description (`P010`); `false` while migrating.
pub(crate) const REQUIRE_DESCRIPTIONS_KEY: &str = "require_descriptions";
/// The `[settings]` keys that are shared project policy, which only the project file may set.
pub(crate) const SHARED_POLICY_SETTINGS: [&str; 4] = [
    REQUIRE_SQL_ANALYSIS_KEY,
    ALLOW_WAREHOUSE_ROUND_TRIPS_KEY,
    WAREHOUSE_COMMENTS_KEY,
    REQUIRE_DESCRIPTIONS_KEY,
];
pub(crate) const QUERY_CHANGE_TRACKING_KEY: &str = "query_change_tracking";
pub(crate) const CONCURRENCY_KEY: &str = "concurrency";
pub(crate) const LEGACY_CONCURRENCY_KEY: &str = "max_concurrency";
pub(crate) const MAX_BATCHES_KEY: &str = "max_batches";
pub(crate) const BATCH_CONCURRENCY_KEY: &str = "batch_concurrency";
pub(crate) const MAX_MICROBATCHES_KEY: &str = "max_microbatches";
pub(crate) const OLD_NAME_VIEWS_KEY: &str = "old_name_views";
pub(crate) const USD_PER_CREDIT_KEY: &str = "usd_per_credit";
pub(crate) const RUN_NAMESPACE_KEY: &str = "run_namespace";
pub(crate) const SHUTDOWN_TIMEOUT_KEY: &str = "shutdown_timeout";
pub(crate) const MAX_FULL_ROWS_KEY: &str = "max_full_rows";
pub(crate) const DBT_DEFER_CLONE_KEY: &str = "defer_clone_from";
pub(crate) const DBT_REUSE_KEYS: [&str; 2] = ["reuse_from", "production_ref"];
pub(crate) const DBT_REMOVED_KEYS: [&str; 2] = ["defer_clone_from", "replay_on_change"];
pub(crate) const ON_SCHEMA_CHANGE_KEY: &str = "on_schema_change";
pub(crate) const REPLAY_ON_CHANGE_KEY: &str = "replay_on_change";
pub(crate) const CHANGE_POLICY_KEYS: [&str; 2] = [ON_SCHEMA_CHANGE_KEY, REPLAY_ON_CHANGE_KEY];
pub(crate) const TEMPLATE_OPEN_TOKEN: &str = "${";
pub(crate) const MODELS_DIRECTORY_NAME: &str = "models";
pub(crate) const UNLIMITED_DIFF_FULL_ROWS: &str = "unlimited";
pub(crate) const ZERO_FIXED_DURATION: &str = "0s";
pub(crate) const DEFAULT_QUERY_ARTIFACT_TTL: &str = "24h";
pub(crate) const DEFAULT_IN_USE_WINDOW: &str = "7d";
pub(crate) const BOUNDED_REPLAY_PREFIX: &str = "bounded-";
pub(crate) const ZERO_FLOAT: f64 = 0.0;
pub(crate) const SHUTDOWN_TIMEOUT_MAX_SECONDS: u64 = 600;
pub(crate) const SUGGESTION_CUTOFF: f64 = 0.6;
pub(crate) const LISTED_SUPPORTED_KEYS_LIMIT: usize = 12;
pub(crate) const RUN_NAMESPACE_MAX_LENGTH: usize = 128;
pub(crate) const SETTING_SNIPPET_INDENT: &str = "            ";
pub(crate) const ADDITIONAL_HELP_SEPARATOR: &str = "\n  = help: ";

/// The `SettingsConfig` fields, which `[settings]` may set.
pub(crate) const UNIT_TEST_MAX_REAL_MODELS_KEY: &str = "unit_test_max_real_models";
pub(crate) const DEFAULT_UNIT_TEST_MAX_REAL_MODELS: i64 = 10;
pub(crate) const TEST_TIMEOUT_KEY: &str = "test_timeout";
pub(crate) const DELTA_COMPILE_KEY: &str = "delta_compile";
pub(crate) const ALLOW_MISSING_SECRETS_KEY: &str = "allow_missing_secrets";
pub(crate) const SCENARIO_TIMEOUT_KEY: &str = "scenario_timeout";
/// How long a cancelled Python step's `ctx.on_cancel` callbacks may run, unless the step sets its own; `[settings]` and each target's `execution_limits` may set it.
pub(crate) const CANCEL_GRACE_KEY: &str = "cancel_grace";
/// Whether a failing audit holds nothing back; `[settings]` and each target may set it.
pub(crate) const IGNORE_AUDIT_FAILURES_KEY: &str = "ignore_audit_failures";
/// Whether a build runs SQL unit tests before their models; `[settings]` and each target may set it.
pub(crate) const RUN_TESTS_KEY: &str = "run_tests";
/// Whether a build creates the functions it selects or calls; `[settings]` and each target may set it.
pub(crate) const BUILD_FUNCTIONS_KEY: &str = "build_functions";
/// A target whose dynamic models stay paused between builds, refreshed only by builds.
pub(crate) const PAUSE_DYNAMIC_KEY: &str = "pause_dynamic";
/// The env file a project or target loads into the environment at start-up; `""` turns it off.
pub(crate) const ENV_FILE_KEY: &str = "env_file";
/// Project entries the layout check allows beside the expected folders.
pub(crate) const EXTRA_PATHS_KEY: &str = "extra_paths";
/// The path segment that would lead an `extra_paths` entry out of the project.
pub(crate) const PARENT_SEGMENT: &str = "..";
/// Whether each run records the machine it ran on in the runs state table.
pub(crate) const RECORD_RUN_HOST_KEY: &str = "record_run_host";
pub(crate) const DEFAULT_TEST_TIMEOUT: &str = "30s";
/// Where unit tests run: `auto`, `local` or `warehouse`; `[settings]` and each target may set it.
pub(crate) const TEST_RUN_ON_KEY: &str = "test_run_on";
/// Where scenarios run, as `test_run_on` does for unit tests.
pub(crate) const SCENARIO_RUN_ON_KEY: &str = "scenario_run_on";
/// The places a test or scenario may run; `auto` picks per test.
pub(crate) const RUN_ON_CHOICES: [&str; 3] = ["auto", "local", "warehouse"];
pub(crate) const DEFAULT_RUN_ON: &str = "auto";
pub(crate) const SETTINGS_KEYS: [&str; 26] = [
    "sql_analysis",
    "require_sql_analysis",
    "query_change_tracking",
    "check_declared_columns",
    "concurrency",
    "auto_load_sources",
    "microbatch_concurrency",
    "microbatch_unaccounted_partition_policy",
    "table_promotion_mode",
    "default_audit_severity",
    "default_audit_run_scope",
    "unit_test_max_real_models",
    "test_timeout",
    "scenario_timeout",
    CANCEL_GRACE_KEY,
    "delta_compile",
    "allow_missing_secrets",
    "allow_warehouse_round_trips",
    IGNORE_AUDIT_FAILURES_KEY,
    RUN_TESTS_KEY,
    BUILD_FUNCTIONS_KEY,
    RECORD_RUN_HOST_KEY,
    TEST_RUN_ON_KEY,
    SCENARIO_RUN_ON_KEY,
    WAREHOUSE_COMMENTS_KEY,
    REQUIRE_DESCRIPTIONS_KEY,
];
pub(crate) const DEFAULTS_KEYS: [&str; 37] = [
    "append_cursor_inclusive",
    "batch_concurrency",
    "batch_size",
    "contract",
    "cursor_end",
    "cursor_format",
    "cursor_future_action",
    "cursor_future_max_distance",
    "cursor_future_warn_after",
    "cursor_start",
    "cursor_start_max_action",
    "cursor_start_max_ahead",
    "cursor_start_warn_after",
    "cursor_watermark_mode",
    "database",
    "full_refresh",
    "function_database",
    "function_dataframe",
    "function_schema",
    "incremental_mode",
    "incremental_strategy",
    "lookback",
    "materialized",
    "max_duration",
    "max_microbatches",
    "merge_exclude_columns",
    "microbatch_strategy",
    "replay_on_change",
    "row_diff_exclude_columns",
    "row_diff_sample_rows",
    "row_diff_sample_seed",
    "row_diff_tolerances",
    "schema",
    "seed_database",
    "seed_schema",
    "tags",
    "unaccounted_partition_policy",
];
/// The MODEL header keys, which `[path_defaults]` entries may set.
pub(crate) const MODEL_HEADER_KEYS: [&str; 79] = [
    "alias",
    "allow_partial_period",
    "append_cursor_inclusive",
    "audit_factories",
    "audits",
    "batch_concurrency",
    "batch_size",
    "bigquery",
    "check_columns",
    "clickhouse",
    "columns",
    "config",
    "constants",
    "contract",
    "cursor",
    "cursor_end",
    "cursor_format",
    "cursor_future_action",
    "cursor_future_max_distance",
    "cursor_future_warn_after",
    "cursor_grain",
    "cursor_inputs",
    "cursor_start",
    "cursor_start_max_action",
    "cursor_start_max_ahead",
    "cursor_start_warn_after",
    "cursor_type",
    "cursor_watermark_mode",
    "database",
    "databricks",
    "description",
    "dynamic_columns",
    "enabled",
    "enums",
    "full_refresh",
    "historical_input",
    "incremental_mode",
    "incremental_strategy",
    "initial_valid_from",
    "invalidate_hard_deletes",
    "lookback",
    "materialized",
    "max_duration",
    "max_microbatches",
    "merge_exclude_columns",
    "microbatch_limit",
    "microbatch_strategy",
    "migrate_force",
    "migrate_from",
    "model_schema",
    "observed_at",
    "old_name_view",
    "on_schema_change",
    "placeholders",
    "post_hooks",
    "pre_hooks",
    "replace_key",
    "replay_on_change",
    "row_diff_exclude_columns",
    "row_diff_sample_rows",
    "row_diff_sample_seed",
    "row_diff_tolerances",
    "schema",
    "snapshot_full_refresh",
    "snapshot_schema_change",
    "snapshot_strategy",
    "snowflake",
    "sql_analysis",
    "sql_validation",
    "sqlserver",
    "table_type",
    "tags",
    "time_travel_retention",
    "unaccounted_partition_policy",
    "unique_key",
    "updated_at",
    "valid_from_column",
    "valid_to_column",
    "warehouse",
];
/// `[pools]`: each pool's limit, the most slots its runs may hold at once.
pub(crate) const POOLS_KEY: &str = "pools";
/// The highest limit a pool may declare.
pub(crate) const MAX_POOL_LIMIT: i64 = 10_000;
/// Where a target's plans read warehouse state: live, or a synced copy checked first.
pub(crate) const PLAN_FROM_KEY: &str = "plan_from";
/// What `plan_from` may name; `live` is the default.
pub(crate) const PLAN_FROM_SOURCES: [&str; 2] = ["live", "synced_state"];
/// `[targets.<target>.sinks.<sink>]`: where a model's sink delivers on that target, as SQLLoad target keys.
pub(crate) const MODEL_SINKS_KEY: &str = "sinks";
/// The model sink key SQLBuild reads and SQLLoad does not: `false` switches the sink off on the target.
pub(crate) const SINK_ENABLED_KEY: &str = "enabled";
pub(crate) const TARGET_KEYS: [&str; 39] = [
    "connection",
    "connections",
    MODEL_SINKS_KEY,
    "catalog_connection",
    "loader_connection",
    "vars",
    "database",
    "schema",
    "loader_schema",
    "default_schema",
    "defer_sources_to",
    "defer_clone_from",
    "defer_preview_to",
    "compile_cache",
    "time_travel_retention",
    "owns_time_travel_retention_namespace",
    "default_table_type",
    "table_type_downgrade",
    "time_travel_retention_decrease",
    "missing_migration_origin",
    "clone",
    "execution_limits",
    "diff",
    "warehouses",
    "build_warehouse",
    "query_warehouse",
    "sync_warehouse",
    "recall",
    "concurrency",
    POOLS_KEY,
    IGNORE_AUDIT_FAILURES_KEY,
    RUN_TESTS_KEY,
    BUILD_FUNCTIONS_KEY,
    PLAN_FROM_KEY,
    PAUSE_DYNAMIC_KEY,
    ENV_FILE_KEY,
    ALLOW_MISSING_SECRETS_KEY,
    TEST_RUN_ON_KEY,
    SCENARIO_RUN_ON_KEY,
];
pub(crate) const CONTROL_KEYS: [&str; 5] = [
    "location",
    "server",
    "sync_at_least_every",
    "sync_retry_after",
    "plan_slots",
];
pub(crate) const CHANGES_KEYS: [&str; 2] = ["counts", "reach"];
pub(crate) const SEMANTIC_SECTION_KEYS: [&str; 1] = ["time_spine"];
/// What `[semantic] time_spine` names: a model, its period column, and, last, that column's granularity.
pub(crate) const TIME_SPINE_KEYS: [&str; 3] = ["model", "column", "granularity"];
/// What `[changes] counts` may list, in the order `--changed` prints them.
pub(crate) const CHANGE_COUNTS: [&str; 2] = ["definition", "source_data"];
/// How far `[changes] reach` lets a change run downstream.
pub(crate) const CHANGE_REACHES: [&str; 2] = ["job", "all"];
/// Shortest safety sync interval, so a typo cannot bring back aggressive warehouse polling.
pub(crate) const MIN_SYNC_INTERVAL_SECONDS: u64 = 60;
pub(crate) const SYNC_INTERVAL_OFF: [&str; 3] = ["0", "0s", "off"];
pub(crate) const SYNC_INTERVAL_HELP: &str =
    "must be a duration of at least '1m' such as '30m', or '0' or 'off' to turn safety syncs off";
/// Shortest wait after a failed warehouse read.
pub(crate) const MIN_SYNC_RETRY_SECONDS: u64 = 1;
pub(crate) const SYNC_RETRY_HELP: &str = "must be a duration of at least '1s' such as '30s'";
/// `[git]` key listing repository paths `--since` extracts with the base revision.
pub(crate) const SINCE_INCLUDE_KEY: &str = "since_include";
pub(crate) const GIT_KEYS: [&str; 2] = ["base_ref", SINCE_INCLUDE_KEY];
pub(crate) const DYNAMIC_KEYS: [&str; 2] = ["allow_ignore_grace", "heartbeat_grace"];
/// How long a paused dynamic model's heartbeat may be silent before another build takes over.
pub(crate) const DEFAULT_HEARTBEAT_GRACE_SECONDS: u64 = 1_800;
/// How often a build that holds dynamic models writes a heartbeat; a grace must exceed it.
pub(crate) const HEARTBEAT_INTERVAL_SECONDS: u64 = 60;
pub(crate) const REVIEW_KEYS: [&str; 4] =
    ["against", "critical_tags", "downstream", "schema_prefix"];
/// `[testing]`'s tables.
pub(crate) const TESTING_KEYS: [&str; 1] = ["local"];
/// `[testing.local]`'s keys.
pub(crate) const TESTING_LOCAL_KEYS: [&str; 1] = ["allow"];
pub(crate) const REVIEW_DOWNSTREAM_POLICIES: [&str; 3] = ["critical", "all", "none"];
pub(crate) const CLONE_KEYS: [&str; 2] = ["allow_as_clone_origin", "allow_as_clone_destination"];
pub(crate) const EXECUTION_LIMIT_KEYS: [&str; 6] = [
    "max_models",
    "max_duration",
    "remediation",
    "test_timeout",
    "scenario_timeout",
    CANCEL_GRACE_KEY,
];
pub(crate) const SNAPSHOT_KEYS: [&str; 4] = [
    "current_state_full_refresh",
    "historical_full_refresh",
    "schema_change",
    "wildcard_check_schema_change",
];
pub(crate) const SCENARIO_KEYS: [&str; 1] = [RUN_NAMESPACE_KEY];
/// `[scenario]` keys only snapshot capture read; capture was removed.
pub(crate) const SCENARIO_REMOVED_KEYS: [&str; 2] = ["local_type_overrides", "snapshot_limits"];
pub(crate) const DBT_KEYS: [&str; 5] = [
    "project_dir",
    "profiles_dir",
    "target",
    "target_path",
    "vars",
];
pub(crate) const LOCAL_DBT_KEYS: [&str; 2] = ["target", "vars"];
pub(crate) const EVENT_FILTER_KEYS: [&str; 2] = ["event_kinds", "min_severity"];
pub(crate) const EVENT_SINK_KEYS: [&str; 4] =
    ["event_kinds", "min_severity", "named", SHUTDOWN_TIMEOUT_KEY];
pub(crate) const EVENT_EXPORT_KINDS: [&str; 8] = [
    "audit",
    "invocation",
    "microbatch",
    "operation",
    "resource",
    "retry",
    "run",
    "statement",
];
/// `EVENT_EXPORT_SEVERITIES` in its declared order, which error messages list.
pub(crate) const EVENT_EXPORT_SEVERITIES: [&str; 4] = ["debug", "info", "warning", "error"];
/// `TIME_TRAVEL_RETENTION_MATERIALIZATIONS` in declared order.
pub(crate) const RETENTION_MATERIALIZATIONS: [&str; 3] = ["table", "incremental", "snapshot"];
pub(crate) const MATERIALIZATION_DEFAULT_KEYS: [&str; 2] = ["time_travel_retention", "table_type"];
/// The target keys naming, from `[targets.<t>.warehouses]`, each command group's warehouse.
pub const WAREHOUSE_GROUP_KEYS: [&str; 3] =
    ["build_warehouse", "query_warehouse", "sync_warehouse"];
pub(crate) const SNAPSHOT_FULL_REFRESH_POLICIES: [&str; 3] =
    ["allow", "deny", "require_confirmation"];
pub(crate) const SNAPSHOT_SCHEMA_CHANGE_POLICIES: [&str; 3] =
    ["append_new_columns", "deny", "require_confirmation"];
pub(crate) const UNACCOUNTED_PARTITION_POLICIES: [&str; 3] =
    ["recover_all", "recover_empty", "synthesize"];
/// `column_contract_mode` values and the `check_declared_columns` value each means.
pub(crate) const COLUMN_CONTRACT_MODES: [(&str, bool); 2] =
    [("implicit", true), ("explicit", false)];
pub(crate) const AUDIT_SEVERITIES: [&str; 2] = ["warn", "error"];
pub(crate) const COLLECTION_RENDERINGS: [&str; 2] = ["value_list", "array"];
pub(crate) const FUTURE_CURSOR_ACTIONS: [&str; 2] = ["cap", "error"];
pub(crate) const MICROBATCH_LIMIT_ACTIONS: [&str; 2] = ["error", "warn"];
pub(crate) const CONTRACT_POLICIES: [&str; 2] = ["none", "enforced"];
/// The frame libraries a Python table function's partition arrives in, the default first.
pub(crate) const FUNCTION_DATAFRAMES: [&str; 2] = ["polars", "pandas"];
pub(crate) const TABLE_TYPES: [&str; 2] = ["permanent", "transient"];
pub(crate) const CONFIRMATION_POLICIES: [&str; 3] = ["deny", "require_confirmation", "allow"];
pub(crate) const INHERIT_VALUE: &str = "inherit";
pub(crate) const DISABLED_VALUE: &str = "disabled";
/// `OnSchemaChange` values, sorted as the error lists them.
pub(crate) const ON_SCHEMA_CHANGE_VALUES: [&str; 4] =
    ["append_new_columns", "fail", "ignore", "sync_all_columns"];
pub(crate) const REPLAY_ON_CHANGE_VALUES: [&str; 3] = ["forward", "full", "bounded-<duration>"];
pub(crate) const ON_SCHEMA_CHANGE_EXAMPLE: &str = "append_new_columns";
pub(crate) const REPLAY_ON_CHANGE_EXAMPLE: &str = "bounded-14d";
pub(crate) const GLOB_SEGMENTS: [&str; 2] = ["*", "**"];
pub(crate) const UNSUPPORTED_GLOB_MARKERS: [char; 3] = ['*', '?', '['];
/// CPython's default `sys.get_int_max_str_digits()`, beyond which `int()` raises.
pub(crate) const PYTHON_INT_MAX_STR_DIGITS: usize = 4_300;
pub(crate) const MICROBATCH_CONCURRENCY_KEY: &str = "microbatch_concurrency";
pub(crate) const REFERENCES_SECTION: &str = "references";
pub(crate) const ENFORCE_EXPLICIT_KEY: &str = "enforce_explicit";
pub(crate) const MICROBATCH_CONCURRENCY_PURPOSE: &str = "to run microbatches concurrently";
/// The keys `sqlbuild_project.toml` may set at its top level. `rules`, `format` and `skills` are read by the rules engine, the formatter and `sqb skills`.
pub(crate) const PROJECT_TOP_LEVEL_KEYS: [&str; 38] = [
    "name",
    "adapter",
    "default_target",
    "connection",
    "connections",
    "targets",
    sqlbuild_core::constants::SETTINGS_SECTION,
    "defaults",
    "constants",
    "cost",
    "cursors",
    "diff",
    "materialization_defaults",
    "microbatches",
    "path_defaults",
    "references",
    "scopes",
    "testing",
    "vars",
    "janitor",
    "migrations",
    "snapshots",
    "scenario",
    "dbt",
    "event_sinks",
    "git",
    "review",
    "dynamic",
    "control",
    "changes",
    "semantic",
    crate::recall::constants::RECALL_SECTION,
    POOLS_KEY,
    ENV_FILE_KEY,
    EXTRA_PATHS_KEY,
    "rules",
    "format",
    "skills",
];
/// Top-level sections an earlier release read, and what replaced each.
pub(crate) const RENAMED_SECTIONS: [(&str, &str); 5] = [
    ("event_exporters", "was replaced by event_sinks.lifecycle"),
    ("sinks", "was renamed event_sinks"),
    (
        "policy",
        "is an unsupported legacy rules configuration; use [rules]",
    ),
    (
        "lint",
        "is an unsupported legacy rules configuration; use [rules]",
    ),
    (
        "kata",
        "is an unsupported legacy rules configuration; use [rules]",
    ),
];

/// The most plans a location may run at once, each in its own interpreter.
pub const MAX_PLAN_SLOTS: i64 = 32;
/// The target key naming the schema SQLBuild keeps its own tables in when `schema = "preserve"`.
pub(crate) const DEFAULT_SCHEMA_KEY: &str = "default_schema";
/// The `schema` value that keeps each node's own schema.
pub(crate) const PRESERVE_VALUE: &str = "preserve";
/// The start of a placeholder that resolves only inside a node.
pub(crate) const CONTEXT_PLACEHOLDER: &str = "${CTX:";
