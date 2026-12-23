//! The `LoadSession` methods a caller session calls, and the exception SQLLoad reads as "doesn't exist".

pub(crate) const EXECUTE: &str = "execute";
pub(crate) const QUERY_TEXT: &str = "query_text";
pub(crate) const COPY_IN: &str = "copy_in";
pub(crate) const LOAD_PARQUET: &str = "load_parquet";
pub(crate) const QUERY_NAMED: &str = "query_named";
pub(crate) const EXECUTE_BOUND: &str = "execute_bound";
pub(crate) const WRITE_ROWS: &str = "write_rows";
pub(crate) const BIGQUERY_JOB: &str = "bigquery_job";
pub(crate) const BIGQUERY_TABLE: &str = "bigquery_table";
pub(crate) const STAGE_FILES: &str = "stage_files";
pub(crate) const QUERY_ARROW: &str = "query_arrow";
pub(crate) const REMOVE_VOLUME_DIRECTORY: &str = "remove_volume_directory";
pub(crate) const CLOSE: &str = "close";
/// The keyword arguments those methods take.
pub(crate) const STATEMENT: &str = "statement";
pub(crate) const QUERY: &str = "query";
pub(crate) const DATA: &str = "data";
pub(crate) const TABLE: &str = "table";
pub(crate) const FILE: &str = "file";
pub(crate) const PARAMETERS: &str = "parameters";
pub(crate) const JOB: &str = "job";
pub(crate) const STAGE: &str = "stage";
pub(crate) const FOLDER: &str = "folder";
pub(crate) const PATH: &str = "path";
/// The class name of a driver's "doesn't exist" error, such as BigQuery's `google.api_core.exceptions.NotFound`.
pub(crate) const NOT_FOUND_ERROR: &str = "NotFound";
