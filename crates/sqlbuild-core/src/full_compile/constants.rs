//! Every reason a compile runs over the whole project, by the name the compile JSON records.

use crate::full_compile::models::FullCompileReason;

/// The compile JSON key, right after `compile_timings`, naming why the compile ran in full, or `null`.
pub const FULL_COMPILE_REASON_KEY: &str = "full_compile_reason";
/// Where a reason's text takes this compile's detail, such as a path.
pub const FULL_COMPILE_DETAIL: &str = "{}";
/// How many edited files a warning names before it counts the rest.
pub const WARNING_NAMED_FILES: usize = 3;

pub const DELTA_OFF: FullCompileReason =
    FullCompileReason::expected("delta_off", "delta compiles are off");
pub const REUSE_OFF: FullCompileReason =
    FullCompileReason::expected("reuse_off", "compile reuse is off");
pub const NO_CACHE: FullCompileReason =
    FullCompileReason::expected("no_cache", "--no-cache was given");
pub const DEBUG: FullCompileReason = FullCompileReason::expected("debug", "--debug was given");
pub const NO_PROJECT_CONFIG: FullCompileReason =
    FullCompileReason::expected("no_project_config", "the project has no configuration file");
pub const SELECTION: FullCompileReason =
    FullCompileReason::expected("selection", "a selection was given");
pub const EXCLUSION: FullCompileReason =
    FullCompileReason::expected("exclusion", "an exclusion was given");
pub const DAG_REQUESTED: FullCompileReason =
    FullCompileReason::expected("dag_requested", "a DAG artifact was requested");
pub const MANIFEST_REQUESTED: FullCompileReason =
    FullCompileReason::expected("manifest_requested", "a manifest was requested");
pub const DEFERRAL: FullCompileReason =
    FullCompileReason::expected("deferral", "deferral was requested");
pub const SQL_VALIDATION_OFF: FullCompileReason =
    FullCompileReason::expected("sql_validation_off", "SQL validation is off");
pub const RICH_LINEAGE: FullCompileReason =
    FullCompileReason::expected("rich_lineage", "rich lineage was requested");
pub const PROFILING_FLAG: FullCompileReason =
    FullCompileReason::expected("profiling_flag", "a profiling flag was given");
pub const OUTPUT_FORMAT_CHANGED: FullCompileReason = FullCompileReason::expected(
    "output_format_changed",
    "the previous compile used the other output format",
);
pub const RULES_CACHE_OFF: FullCompileReason =
    FullCompileReason::expected("rules_cache_off", "the Rules cache is off");
pub const SEMANTIC_EXPORTS: FullCompileReason = FullCompileReason::expected(
    "semantic_exports",
    "the project exports semantic views, which SQLMetric plans over every model",
);
pub const EDIT_VERIFICATION: FullCompileReason =
    FullCompileReason::expected("edit_verification", "the delta compile is being verified");
pub const NO_PREVIOUS_COMPILE: FullCompileReason =
    FullCompileReason::expected("no_previous_compile", "no previous compile is stored");
pub const PREVIOUS_COMPILE_ERRORS: FullCompileReason = FullCompileReason::expected(
    "previous_compile_errors",
    "the previous compile reported errors",
);
pub const INTERRUPTED_WRITE: FullCompileReason = FullCompileReason::expected(
    "interrupted_write",
    "the previous compile stopped while writing target/",
);
pub const RULES_CACHE_MISSING: FullCompileReason = FullCompileReason::expected(
    "rules_cache_missing",
    "the Rules cache holds no findings for an unchanged model",
);
pub const STORED_PROBLEMS_ELSEWHERE: FullCompileReason = FullCompileReason::expected(
    "stored_problems_elsewhere",
    "the previous compile reports problems in files the edit leaves alone",
);
pub const INVOCATION_CHANGED: FullCompileReason =
    FullCompileReason::expected("invocation_changed", "the command invocation changed");
pub const RUNTIME_CHANGED: FullCompileReason =
    FullCompileReason::expected("runtime_changed", "the Python runtime changed");
pub const SEARCH_PATH_CHANGED: FullCompileReason =
    FullCompileReason::expected("search_path_changed", "a Python search path entry changed");
pub const ENVIRONMENT_NAMES_CHANGED: FullCompileReason = FullCompileReason::expected(
    "environment_names_changed",
    "the set of tracked environment variables changed",
);
pub const ENVIRONMENT_CHANGED: FullCompileReason = FullCompileReason::expected(
    "environment_changed",
    "a tracked environment variable changed",
);
pub const SETTINGS_CHANGED: FullCompileReason =
    FullCompileReason::expected("settings_changed", "provider settings inputs changed");
pub const MODULES_CHANGED: FullCompileReason = FullCompileReason::expected(
    "modules_changed",
    "an imported Python module outside the project changed",
);
pub const TARGET_CHANGED: FullCompileReason =
    FullCompileReason::expected("target_changed", "the compiled target changed");
pub const FILES_ADDED_OR_REMOVED: FullCompileReason =
    FullCompileReason::expected("files_added_or_removed", "{} was added or removed");
pub const PROJECT_FILE_CHANGED: FullCompileReason =
    FullCompileReason::expected("project_file_changed", "{} changed");
pub const REFERENCES_CHANGED: FullCompileReason =
    FullCompileReason::expected("references_changed", "{} changed what it references");
pub const DECLARATIONS_CHANGED: FullCompileReason = FullCompileReason::expected(
    "declarations_changed",
    "{} changed the declarations it uses",
);
pub const HEADER_CHANGED: FullCompileReason = FullCompileReason::expected("header_changed", "{}");
pub const EDIT_DOES_NOT_PARSE: FullCompileReason =
    FullCompileReason::expected("edit_does_not_parse", "{} does not parse");
pub const EDIT_REPORTS_ERRORS: FullCompileReason =
    FullCompileReason::expected("edit_reports_errors", "the edit reports errors");
pub const DIAGNOSTICS_ELSEWHERE_CHANGED: FullCompileReason = FullCompileReason::expected(
    "diagnostics_elsewhere_changed",
    "the edit changed diagnostics in files it leaves alone",
);
pub const ANALYSIS_ORDER_CHANGED: FullCompileReason = FullCompileReason::expected(
    "analysis_order_changed",
    "the project's analysis order changed",
);
pub const EDIT_UNREADABLE: FullCompileReason =
    FullCompileReason::expected("edit_unreadable", "{} cannot be read");
pub const TEST_COUNT_CHANGED: FullCompileReason = FullCompileReason::expected(
    "test_count_changed",
    "an edited SQL test file changed its test count",
);
pub const TEST_CHAIN_CHANGED: FullCompileReason =
    FullCompileReason::expected("test_chain_changed", "{} now covers other models");
pub const TEST_MODEL_MISSING: FullCompileReason = FullCompileReason::expected(
    "test_model_missing",
    "{} tests a model the previous compile lacks",
);
pub const TOO_MANY_MODELS: FullCompileReason =
    FullCompileReason::expected("too_many_models", "too many models would compile again");
pub const SHAPES_REACH_TOO_FAR: FullCompileReason =
    FullCompileReason::expected("shapes_reach_too_far", "changed shapes reach too far");
pub const CUSTOM_RULE_READS_MORE: FullCompileReason = FullCompileReason::expected(
    "custom_rule_reads_more",
    "a custom rule read more than the changed models",
);
pub const CUSTOM_RULE_PROJECT_WIDE: FullCompileReason = FullCompileReason::expected(
    "custom_rule_project_wide",
    "a project-wide custom rule must run again",
);
pub const CUSTOM_RULE_OUTSIDE_EDIT: FullCompileReason = FullCompileReason::expected(
    "custom_rule_outside_edit",
    "a custom rule must run again for a model the edit leaves alone",
);
pub const CUSTOM_RULE_MATERIALIZATION: FullCompileReason = FullCompileReason::expected(
    "custom_rule_materialization",
    "custom rules select models by their materialization",
);
pub const CUSTOM_RULE_READS_HEADER: FullCompileReason =
    FullCompileReason::expected("custom_rule_reads_header", "{}");
pub const AUDITS_JOBS_SELECT: FullCompileReason = FullCompileReason::expected(
    "audits_jobs_select",
    "a model's audits changed in a project whose jobs or sensors select nodes",
);
pub const CROSS_MODEL_RULE: FullCompileReason = FullCompileReason::expected(
    "cross_model_rule",
    "SQBRPERFORMANCE102 compares keys and readers across models",
);
pub const COLUMN_FAMILIES_CHANGED: FullCompileReason = FullCompileReason::expected(
    "column_families_changed",
    "a model's dynamic column families changed",
);
pub const COLUMNS_READ_CHANGED: FullCompileReason = FullCompileReason::expected(
    "columns_read_changed",
    "model {} changed the columns it declares, which a macro reads",
);
pub const COLUMNS_INFERRED_CHANGED: FullCompileReason = FullCompileReason::expected(
    "columns_inferred_changed",
    "model {} decides the inferred columns a macro reads",
);
pub const COLUMNS_OUTSIDE_DELTA: FullCompileReason = FullCompileReason::expected(
    "columns_outside_delta",
    "a macro read the declared columns of {}, which the edit does not recompile",
);
pub const LOAD_READS_PROJECT: FullCompileReason = FullCompileReason::expected(
    "load_reads_project",
    "a load's job: or tag: depends_on needs the whole project's nodes",
);
pub const NO_FILE_CHANGED: FullCompileReason =
    FullCompileReason::unexpected("no_file_changed", "no project file changed");
pub const REUSE_CHECK_SKIPPED: FullCompileReason =
    FullCompileReason::unexpected("reuse_check_skipped", "the reuse check did not run");
pub const OUTPUT_UNREADABLE: FullCompileReason =
    FullCompileReason::unexpected("output_unreadable", "the stored output cannot be replayed");
pub const NO_PROJECT_IMAGE: FullCompileReason = FullCompileReason::unexpected(
    "no_project_image",
    "the previous compile recorded no project image",
);
pub const IMAGE_UNREADABLE: FullCompileReason =
    FullCompileReason::unexpected("image_unreadable", "the project image cannot be read");
pub const IMAGE_FACT_UNRECORDED: FullCompileReason =
    FullCompileReason::unexpected("image_fact_unrecorded", "{}");
pub const NOTHING_CAPTURED: FullCompileReason =
    FullCompileReason::unexpected("nothing_captured", "the delta compile captured nothing");
pub const NO_RECORDED_HEADER: FullCompileReason =
    FullCompileReason::unexpected("no_recorded_header", "{} has no recorded header");
pub const STORED_SQL_UNREADABLE: FullCompileReason = FullCompileReason::unexpected(
    "stored_sql_unreadable",
    "the previous compile's SQL for a model the edit leaves alone is unreadable",
);
pub const LINT_KEYS_NOT_RECORDED: FullCompileReason = FullCompileReason::unexpected(
    "lint_keys_not_recorded",
    "the lint keys of the {} were not recorded",
);
pub const LINT_KEY_MISSING: FullCompileReason =
    FullCompileReason::unexpected("lint_key_missing", "{} has no recorded lint key");
pub const CUSTOM_RULE_SUBJECTS_NOT_RECORDED: FullCompileReason = FullCompileReason::unexpected(
    "custom_rule_subjects_not_recorded",
    "the custom rules' subjects were not recorded",
);
pub const SEMANTIC_COVERAGE_NOT_RECORDED: FullCompileReason = FullCompileReason::unexpected(
    "semantic_coverage_not_recorded",
    "the previous compile recorded no semantic coverage",
);
pub const BUILT_IN_RULES_NOT_RUN: FullCompileReason = FullCompileReason::unexpected(
    "built_in_rules_not_run",
    "the previous compile did not run the built-in rules",
);
pub const RULES_REQUEST_FINDINGS: FullCompileReason = FullCompileReason::unexpected(
    "rules_request_findings",
    "the rules request carries initial findings",
);
pub const RULES_REQUEST_MODEL_NEW: FullCompileReason = FullCompileReason::unexpected(
    "rules_request_model_new",
    "a recompiled model is new to the rules request",
);
pub const NO_RULES_REQUEST: FullCompileReason = FullCompileReason::unexpected(
    "no_rules_request",
    "the delta compile retained no rules request",
);
pub const NO_MODELS_ANALYSED: FullCompileReason =
    FullCompileReason::unexpected("no_models_analysed", "the delta compile analysed no models");
pub const UNCOMPILED_MODEL: FullCompileReason = FullCompileReason::unexpected(
    "uncompiled_model",
    "the delta compile reported a model it did not compile as missing",
);
pub const UNDISCOVERED_SOURCE: FullCompileReason = FullCompileReason::unexpected(
    "undiscovered_source",
    "the delta compile read a source it did not discover",
);
pub const INJECTION_IN_USE: FullCompileReason = FullCompileReason::unexpected(
    "injection_in_use",
    "the delta compile's injection is still in use",
);
pub const NO_REPORT: FullCompileReason =
    FullCompileReason::unexpected("no_report", "the delta compile recorded no report");
pub const REPORT_INCOMPLETE: FullCompileReason = FullCompileReason::unexpected(
    "report_incomplete",
    "the delta compile's report is incomplete",
);
pub const STORED_REPORT_CHANGED: FullCompileReason =
    FullCompileReason::unexpected("stored_report_changed", "the stored report changed");
pub const REPORTS_DIFFER: FullCompileReason =
    FullCompileReason::unexpected("reports_differ", "the reports do not line up");
pub const EDIT_COMPILE_FAILED: FullCompileReason =
    FullCompileReason::unexpected("edit_compile_failed", "the delta compile failed");
pub const DIAGNOSTICS_ELSEWHERE_UNCONFIRMED: FullCompileReason = FullCompileReason::unexpected(
    "diagnostics_elsewhere_unconfirmed",
    "the delta compile's diagnostics in files the edit leaves alone differ from the full compile's",
);

/// Every reason, for listing and checking them.
pub const FULL_COMPILE_REASONS: &[FullCompileReason] = &[
    DELTA_OFF,
    REUSE_OFF,
    NO_CACHE,
    DEBUG,
    NO_PROJECT_CONFIG,
    SELECTION,
    EXCLUSION,
    DAG_REQUESTED,
    MANIFEST_REQUESTED,
    DEFERRAL,
    SQL_VALIDATION_OFF,
    RICH_LINEAGE,
    PROFILING_FLAG,
    OUTPUT_FORMAT_CHANGED,
    RULES_CACHE_OFF,
    SEMANTIC_EXPORTS,
    EDIT_VERIFICATION,
    NO_PREVIOUS_COMPILE,
    PREVIOUS_COMPILE_ERRORS,
    INTERRUPTED_WRITE,
    RULES_CACHE_MISSING,
    STORED_PROBLEMS_ELSEWHERE,
    INVOCATION_CHANGED,
    RUNTIME_CHANGED,
    SEARCH_PATH_CHANGED,
    ENVIRONMENT_NAMES_CHANGED,
    ENVIRONMENT_CHANGED,
    SETTINGS_CHANGED,
    MODULES_CHANGED,
    TARGET_CHANGED,
    FILES_ADDED_OR_REMOVED,
    PROJECT_FILE_CHANGED,
    REFERENCES_CHANGED,
    DECLARATIONS_CHANGED,
    HEADER_CHANGED,
    EDIT_DOES_NOT_PARSE,
    EDIT_REPORTS_ERRORS,
    DIAGNOSTICS_ELSEWHERE_CHANGED,
    ANALYSIS_ORDER_CHANGED,
    EDIT_UNREADABLE,
    TEST_COUNT_CHANGED,
    TEST_CHAIN_CHANGED,
    TEST_MODEL_MISSING,
    TOO_MANY_MODELS,
    SHAPES_REACH_TOO_FAR,
    CUSTOM_RULE_READS_MORE,
    CUSTOM_RULE_PROJECT_WIDE,
    CUSTOM_RULE_OUTSIDE_EDIT,
    CUSTOM_RULE_MATERIALIZATION,
    CUSTOM_RULE_READS_HEADER,
    AUDITS_JOBS_SELECT,
    CROSS_MODEL_RULE,
    COLUMN_FAMILIES_CHANGED,
    COLUMNS_READ_CHANGED,
    COLUMNS_INFERRED_CHANGED,
    COLUMNS_OUTSIDE_DELTA,
    LOAD_READS_PROJECT,
    NO_FILE_CHANGED,
    REUSE_CHECK_SKIPPED,
    OUTPUT_UNREADABLE,
    NO_PROJECT_IMAGE,
    IMAGE_UNREADABLE,
    IMAGE_FACT_UNRECORDED,
    NOTHING_CAPTURED,
    NO_RECORDED_HEADER,
    STORED_SQL_UNREADABLE,
    LINT_KEYS_NOT_RECORDED,
    LINT_KEY_MISSING,
    CUSTOM_RULE_SUBJECTS_NOT_RECORDED,
    SEMANTIC_COVERAGE_NOT_RECORDED,
    BUILT_IN_RULES_NOT_RUN,
    RULES_REQUEST_FINDINGS,
    RULES_REQUEST_MODEL_NEW,
    NO_RULES_REQUEST,
    NO_MODELS_ANALYSED,
    UNCOMPILED_MODEL,
    UNDISCOVERED_SOURCE,
    INJECTION_IN_USE,
    NO_REPORT,
    REPORT_INCOMPLETE,
    STORED_REPORT_CHANGED,
    REPORTS_DIFFER,
    EDIT_COMPILE_FAILED,
    DIAGNOSTICS_ELSEWHERE_UNCONFIRMED,
];
