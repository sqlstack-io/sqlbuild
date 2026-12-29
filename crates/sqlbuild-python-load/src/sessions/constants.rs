//! The `LoadSession` methods a caller session calls, how long a load waits quietly for their closes, and the exception SQLLoad reads as "doesn't exist".

use std::time::Duration;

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
/// The name of the thread a dropped session closes on.
pub(crate) const CLOSE_THREAD: &str = "sqlbuild-load-session-close";
/// How long a load waits for its sessions' closes before saying on stderr that it is waiting.
pub(crate) const SLOW_CLOSE: Duration = Duration::from_secs(2);
/// How often a load checks whether its sessions have closed, until `SLOW_CLOSE`.
pub(crate) const CLOSE_POLL: Duration = Duration::from_millis(5);
/// What stderr shows while a slow close holds the command, and once it ends.
pub(crate) const CLOSING_MESSAGE: &str = "Closing warehouse sessions...";
pub(crate) const CLOSED_LABEL: &str = "Warehouse sessions closed";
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
