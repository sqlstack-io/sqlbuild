"""Databricks adapter constants."""

RENAMED_CONNECTION_KEYS: dict[str, str] = {"host": "server_hostname", "warehouse_id": "http_path"}
OAUTH_CLIENT_KEYS: tuple[str, str] = ("client_id", "client_secret")
TOKEN_KEY: str = "token"
NON_ROW_RESULT_COLUMN_NAMES: frozenset[str] = frozenset({"status", "result"})
TABLE_RELATION_METADATA_TYPES: frozenset[str] = frozenset({"managed", "external", "base table"})
DELTA_RELATION_FORMAT: str = "delta"
DELTA_DEFAULT_LOG_RETENTION_DAYS: int = 30
DELTA_DEFAULT_DELETED_FILE_RETENTION_DAYS: int = 7
DELTA_COLUMN_MAPPING_PROPERTY: str = "delta.columnMapping.mode"
DELTA_COLUMN_MAPPING_NAME_MODE: str = "name"
DELTA_ENABLED_PROPERTY_VALUE: str = "true"
RELATION_NOT_FOUND_ERROR_CLASSES: tuple[str, ...] = (
    "TABLE_OR_VIEW_NOT_FOUND",
    "SCHEMA_NOT_FOUND",
    "CATALOG_NOT_FOUND",
    "NO_SUCH_CATALOG_EXCEPTION",
)
UNDEFINED_TABLE_SQLSTATE: str = "42P01"
SERVER_OPERATION_ERROR_CLASS_NAME: str = "ServerOperationError"
MERGE_OPERATION_COLUMN: str = "__sqlbuild_op"
DETAILED_TABLE_INFORMATION_MARKER: str = "# detailed table information"
DESCRIBE_DETAIL_ROW_WIDTH: int = 2
TEMPORARY_FUNCTION_PREFIX: str = "__sqb_test__"
MAX_PARAMETER_MARKERS: int = 255
USAGE_NAME_CHUNK_SIZE: int = MAX_PARAMETER_MARKERS - 5
USAGE_UNAVAILABLE_REASON: str = (
    "cannot read system.access.table_lineage (needs Unity Catalog with the access system "
    "schema enabled, and USE CATALOG, USE SCHEMA and SELECT on it)"
)
USAGE_UNAVAILABLE_ERROR_CLASSES: tuple[str, ...] = (
    "INSUFFICIENT_PERMISSIONS",
    "PERMISSION_DENIED",
    "TABLE_OR_VIEW_NOT_FOUND",
    "SCHEMA_NOT_FOUND",
    "CATALOG_NOT_FOUND",
    "NO_SUCH_CATALOG_EXCEPTION",
    "UC_NOT_ENABLED",
)
USAGE_UNAVAILABLE_SQLSTATES: frozenset[str] = frozenset({"42501", "42P01", "42704"})
LINEAGE_VIEW_SOURCE_TYPES: tuple[str, ...] = ("VIEW", "MATERIALIZED_VIEW", "METRIC_VIEW")
CURRENT_CATALOG_INFORMATION_SCHEMA: str = "information_schema"
STRING_LITERAL_ESCAPES: dict[int, str] = str.maketrans({"\\": "\\\\", "'": "\\'"})
FULL_WRITE_HISTORY_OPERATIONS: frozenset[str] = frozenset(
    {"CREATE TABLE AS SELECT", "REPLACE TABLE AS SELECT", "CREATE OR REPLACE TABLE AS SELECT"}
)
CLONE_HISTORY_OPERATION: str = "CLONE"
ROW_PRESERVING_HISTORY_OPERATIONS: frozenset[str] = frozenset(
    {"SET TBLPROPERTIES", "CHANGE COLUMN", "CHANGE COLUMNS"}
)
REBUILT_TABLE_HISTORY_LIMIT: int = 4
HISTORY_OPERATION_COLUMN: str = "operation"
HISTORY_METRICS_COLUMN: str = "operationMetrics"
OUTPUT_ROWS_METRIC: str = "numOutputRows"
METRIC_PAIR_WIDTH: int = 2
DESCRIBE_SECTION_PREFIX: str = "#"
QUERY_TAG_PREFIX: str = "sqlbuild_"
QUERY_TAG_VALUE_CHARACTERS: int = 128
RUN_QUERY_TAG_KEY: str = f"{QUERY_TAG_PREFIX}run_id"
UNFINISHED_QUERY_STATUSES: tuple[str, ...] = (
    "QUEUED",
    "STARTED",
    "COMPILING",
    "COMPILED",
    "RUNNING",
)
QUERY_HISTORY_PATH: str = "/api/2.0/sql/history/queries"
CANCEL_STATEMENT_PATH: str = "/api/2.0/sql/statements/{statement_id}/cancel"
QUERY_HISTORY_PAGE_SIZE: int = 999
REST_TIMEOUT_SECONDS: float = 30.0
WAREHOUSE_HTTP_PATH_PREFIXES: tuple[str, ...] = ("sql/1.0/warehouses/", "sql/1.0/endpoints/")
CLUSTER_HISTORY_MESSAGE: str = (
    "query history lists only SQL warehouse statements, and this connection's http_path is not "
    "a SQL warehouse; connect through a SQL warehouse"
)
DESCRIBE_COMMENT_LABEL: str = "comment"
CREATE_RACE_CONFLICTS: tuple[str, ...] = (
    "delta_protocol_changed",
    "protocolchangedexception",
    "table_or_view_already_exists",
    "schema_already_exists",
)

STAGING_LOCAL_PATH_KEY: str = "staging_allowed_local_path"

# Date and timestamp constants, with `{}` taking the quoted ISO text.
# TIMESTAMP is an instant here, so it holds offset timestamps and TIMESTAMP_NTZ naive ones.
DATABRICKS_DATETIME_FORMS: dict[str, str] = {
    "date": "DATE {}",
    "timestamp": "TIMESTAMP_NTZ {}",
    "timestamptz": "TIMESTAMP {}",
}
