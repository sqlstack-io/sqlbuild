"""Adapter names whose sessions need more than SQL statements."""

DUCKDB_BACKED_ADAPTERS: frozenset[str] = frozenset({"duckdb", "motherduck"})
SNOWFLAKE_ADAPTER: str = "snowflake"
POSTGRES_ADAPTER: str = "postgres"
BIGQUERY_ADAPTER: str = "bigquery"
CLICKHOUSE_ADAPTER: str = "clickhouse"
DATABRICKS_VOLUME_KEY: str = "volume"
SOURCE_LOADS: str = "sources"
PYTHON_TABLE_LOADS: str = "python_tables"
DATABRICKS_ADAPTER: str = "databricks"
DARWIN_USER_TEMP_DIR: str = "CS_DARWIN_USER_TEMP_DIR"
PRIVILEGE_SQLSTATE: str = "42501"
ROLE_KEY: str = "role"
IDENTITY_KEYS: tuple[str, ...] = (ROLE_KEY, "user", "username")
PRIVILEGE_FRAGMENTS: tuple[str, ...] = (
    "permission denied",
    "must be owner of",
    "insufficient privilege",
    "not enough privileges",
    "insufficient_permissions",
)
SETTINGS_KEY: str = "settings"
LOAD_SETTING_CONFLICT_CODE: str = "A723"
ARROW_FILE: str = "part-0.arrow"
ARROW_BATCH_ROWS: int = 100_000
