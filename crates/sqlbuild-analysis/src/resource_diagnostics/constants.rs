//! Fixed texts of the compile-input resource diagnostics.

pub(crate) const LINE_COMMENT_START: &str = "--";
pub(crate) const BLOCK_COMMENT_START: &str = "/*";
pub(crate) const BLOCK_COMMENT_END: &str = "*/";
pub(crate) const UNCLOSED_BLOCK_COMMENT: &str = "SQL contains an unclosed block comment";
pub(crate) const INCREMENTAL: &str = "incremental";
pub(crate) const ROLLING_WINDOW: &str = "rolling_window";
pub(crate) const RELATION_KINDS: [&str; 4] = ["ref", "source", "seed", "dbt_ref"];
pub(crate) const CURSOR_HELP: &str = "read the data through __ref(), __source() or __seed() so its cursor can bound the window, or use materialized table if the model has no upstream data";
/// An adapter whose comments are descriptions with documented length limits.
pub(crate) const BIGQUERY_ADAPTER: &str = "bigquery";
/// An adapter whose comments are extended properties with a documented length limit.
pub(crate) const SQLSERVER_ADAPTER: &str = "sqlserver";
/// BigQuery's longest table description, in characters (BigQuery quotas and limits).
pub(crate) const BIGQUERY_TABLE_DESCRIPTION_CHARACTERS: usize = 16_384;
/// BigQuery's longest column description, in characters (BigQuery quotas and limits).
pub(crate) const BIGQUERY_COLUMN_DESCRIPTION_CHARACTERS: usize = 1_024;
/// SQL Server's longest extended property value, 7,500 bytes, in UTF-16 code units.
pub(crate) const SQLSERVER_PROPERTY_UNITS: usize = 3_750;
