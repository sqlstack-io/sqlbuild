"""Where adapter code may run raw statements on a warehouse client."""

AUDITED_ROOTS: tuple[str, ...] = ("adapter", "adapters")
RAW_RECEIVERS: frozenset[str] = frozenset({"client", "raw_connection", "raw_cursor"})
STATEMENT_METHODS: frozenset[str] = frozenset(
    {"execute", "executemany", "query", "query_row_block_stream"}
)
APPROVED_BOUNDARIES: dict[str, frozenset[tuple[str, str]]] = {
    "adapter/contract/classes/duckdb_backed_adapter.py": frozenset(
        {("DuckDbBackedAdapter._set_utc_time_zone", "execute")}
    ),
    "adapter/contract/classes/observed_connection.py": frozenset(
        {
            ("ObservedConnection.execute", "execute"),
            ("ObservedConnection.executemany", "executemany"),
        }
    ),
    "adapter/contract/classes/observed_cursor.py": frozenset(
        {
            ("ObservedCursor.execute", "execute"),
            ("ObservedCursor.executemany", "executemany"),
        }
    ),
    "adapters/bigquery/classes/bigquery_connection.py": frozenset(
        {("_BigQueryConnection.query_job", "query")}
    ),
    "adapters/clickhouse/_helpers/recall_store.py": frozenset(
        {("run_recall_query", "query_row_block_stream")}
    ),
    "adapters/clickhouse/classes/clickhouse_connection.py": frozenset(
        {("_ClickHouseConnection._run", "query")}
    ),
    "adapters/databricks/classes/databricks_connection.py": frozenset(
        {("_DatabricksConnection._run_setting", "execute")}
    ),
    "adapters/databricks/classes/tagged_databricks_cursor.py": frozenset(
        {
            ("TaggedDatabricksCursor.execute", "execute"),
            ("TaggedDatabricksCursor.executemany", "executemany"),
        }
    ),
    "adapters/postgres/classes/postgres_connection.py": frozenset(
        {("_PostgresConnection._apply_statement_timeout", "execute")}
    ),
}
RAW_FACTORY_METHODS: frozenset[str] = frozenset({"cursor"})
