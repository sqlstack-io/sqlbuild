//! Persisted migration identity constants.

/// Syntax tree fields that record only how the SQL was spelled, such as an optional `AS` or `ASC`.
pub(crate) const SPELLING_FIELDS: &[&str] = &[
    "span",
    "keyword_span",
    "alias_explicit_as",
    "alias_keyword",
    "explicit_asc",
    "comment_written",
    "written_as",
    "integer_spelling",
    "double_colon_syntax",
];
pub(crate) const FUNCTION_KEYS: &[&str] = &["function", "aggregate_function"];
pub(crate) const COLUMN_KEY: &str = "column";
pub(crate) const WITH_KEY: &str = "with";
pub(crate) const TABLE_KEY: &str = "table";
pub(crate) const NUMBER_LITERAL: &str = "number";

pub(crate) const REF_MARKER: &str = r#"__ref\(\s*(?:"([^"]+)"|'([^']+)')\s*\)"#;
pub(crate) const EXCLUDED_CONFIG: &[&str] = &[
    "batch_size",
    "full_refresh",
    "incremental_mode",
    "incremental_strategy",
    "lookback",
    "materialized",
    "max_microbatches",
    "microbatch_limit",
    "microbatch_strategy",
    "on_schema_change",
    "snapshot_full_refresh",
    "snapshot_schema_change",
];
pub(crate) const COLUMN_ADDED: &str = "column_added";
pub(crate) const COLUMN_TYPE_CHANGED: &str = "column_type_changed";
pub(crate) const POLICY_DENY: &str = "deny";
pub(crate) const POLICY_FAIL: &str = "fail";
pub(crate) const MODEL_DONE: &str = "done";
pub(crate) const MODEL_RENAMED: &str = "renamed";
pub(crate) const MODEL_CONFLICT: &str = "conflict";
/// The mark of a ClickHouse type that holds NULL.
pub(crate) const NULLABLE_TYPE_MARK: &str = "NULLABLE(";
/// The dialect whose national text types store more than its other text types.
pub(crate) const NATIONAL_TEXT_DIALECT: &str = "tsql";
/// Spellings of text types that hold national characters.
pub(crate) const NATIONAL_TEXT_PREFIXES: [&str; 4] = ["NATIONAL", "NCHAR", "NTEXT", "NVARCHAR"];
