"""Adapter names whose sessions need more than SQL statements."""

DUCKDB_BACKED_ADAPTERS: frozenset[str] = frozenset({"duckdb", "motherduck"})
SNOWFLAKE_ADAPTER: str = "snowflake"
POSTGRES_ADAPTER: str = "postgres"
BIGQUERY_ADAPTER: str = "bigquery"
CLICKHOUSE_ADAPTER: str = "clickhouse"
SESSION_CALLS: dict[str, tuple[str, ...]] = {
    "postgres": ("copy_in",),
    "clickhouse": ("copy_in", "write_rows"),
    "duckdb": ("execute_bound",),
    "motherduck": ("execute_bound",),
    "bigquery": ("load_parquet", "bigquery_api"),
    "snowflake": ("query_named",),
    "databricks": ("query_named", "volume_files"),
}
DATABRICKS_VOLUME_KEY: str = "volume"
SQLLOAD_OPTION_KEYS: dict[str, tuple[str, ...]] = {"databricks": (DATABRICKS_VOLUME_KEY,)}
IN_PLACE_OPTION_KEYS: dict[str, tuple[str, ...]] = {"snowflake": ("load_method",)}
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
