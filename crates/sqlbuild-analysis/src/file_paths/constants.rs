//! Which DuckDB functions read files, and how an unspliceable path is refused.

/// DuckDB table and scalar functions whose first argument is a file path or a list of them.
pub(crate) const FILE_PATH_FUNCTIONS: &[&str] = &[
    "delta_scan",
    "glob",
    "iceberg_metadata",
    "iceberg_scan",
    "iceberg_snapshots",
    "parquet_bloom_probe",
    "parquet_file_metadata",
    "parquet_kv_metadata",
    "parquet_metadata",
    "parquet_scan",
    "parquet_schema",
    "read_blob",
    "read_csv",
    "read_csv_auto",
    "read_json",
    "read_json_auto",
    "read_json_objects",
    "read_json_objects_auto",
    "read_ndjson",
    "read_ndjson_auto",
    "read_ndjson_objects",
    "read_parquet",
    "read_text",
    "read_xlsx",
    "sniff_csv",
    "st_read",
];

/// Lowercase words at least one of which SQL holding a file path contains, so other SQL is not scanned.
pub(crate) const FILE_PATH_WORDS: &[&str] = &[
    "attach",
    "copy",
    "delta_scan",
    "glob",
    "iceberg_",
    "parquet_",
    "read_",
    "sniff_csv",
    "st_read",
];

/// Lowercase `ATTACH` types whose path is a database file; any other `TYPE`, such as `postgres`, takes a connection string.
pub(crate) const FILE_ATTACH_TYPES: &[&str] = &["duckdb", "sqlite"];

/// Lowercase keywords a quoted file scan follows, as in `FROM 'orders.csv'`.
pub(crate) const FILE_SCAN_KEYWORDS: &[&str] = &["from", "join"];

/// The DuckDB dialects whose SQL reads files from where `sqb` runs.
pub(crate) const FILE_PATH_DIALECTS: &[&str] = &["duckdb", "motherduck"];

/// A relative file path written so the project root can't be put in front of it.
pub const UNSPLICEABLE_FILE_PATH_CODE: &str = "P030";

/// The P030 message.
pub(crate) const UNSPLICEABLE_FILE_PATH_MESSAGE: &str =
    "this file path is built by an expression, so SQLBuild can't resolve it from the project root";

/// The P030 remedy.
pub const UNSPLICEABLE_FILE_PATH_HELP: &str =
    "write the path as a string literal relative to the project root, or as an absolute path";
