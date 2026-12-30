"""SQL Server adapter constants."""

BOOLEAN_RETURN_TYPE: str = "BIT"
DBNAME_KEY: str = "dbname"
LOGIN_TIMEOUT_KEY: str = "login_timeout"
DEFAULT_LOGIN_TIMEOUT_SECONDS: int = 30
LOCAL_SERVER_NAMES: frozenset[str] = frozenset({".", "(local)", "localhost"})
LOOPBACK_ADDRESS: str = "127.0.0.1"
INSTANCE_SEPARATOR: str = "\\"
LOCALHOST: str = "localhost"
CERTIFICATE_ERROR: str = "certificate"
DRIVER_BOOLEANS: dict[str, str] = {"true": "yes", "false": "no"}
ENCRYPTION_MODES: dict[str, str] = {**DRIVER_BOOLEANS, "on": "yes", "off": "no", "required": "yes"}
TABLE_FUNCTION_RETURN_TYPE: str = "TABLE"
DIFF_CHARACTER_LENGTH_TYPES: frozenset[str] = frozenset(
    {"binary", "char", "nchar", "nvarchar", "varbinary", "varchar"}
)
ALTERED_TEXT_CONDITION_SQL: str = (
    "CAST(CAST({column}{collate} AS {target}) AS NVARCHAR(MAX)) COLLATE Latin1_General_BIN2 "
    "<> CAST({column} AS NVARCHAR(MAX)) COLLATE Latin1_General_BIN2 "
    "OR LEN(CAST(CAST({column}{collate} AS {target}) AS NVARCHAR(MAX)) + N'x') "
    "< LEN(CAST({source} AS NVARCHAR(MAX)) + N'x')"
)
ALTERED_TEXT_PROBE_SQL: str = (
    "SELECT TOP 1 CAST({column} AS NVARCHAR(MAX)) FROM {relation} WHERE "
    + ALTERED_TEXT_CONDITION_SQL
)
GUARDED_TEXT_CAST_SQL: str = (
    "CASE WHEN " + ALTERED_TEXT_CONDITION_SQL + " THEN CAST(CAST(N'sqlbuild: source column "
    "{name} holds text that {target} would cut or change, such as ' "
    "+ LEFT(CAST({column} AS NVARCHAR(MAX)), 60) AS INT) AS {target}) "
    "ELSE CAST({column} AS {target}) END"
)
TEXT_COLLATIONS_SQL: str = (
    "SELECT c.name, c.collation_name, COLLATIONPROPERTY(c.collation_name, 'CodePage') "
    "FROM sys.columns AS c WHERE c.object_id = OBJECT_ID(N'{relation}') "
    "AND TYPE_NAME(c.system_type_id) IN ('char', 'varchar') "
    "AND COALESCE(PARSENAME(N'{relation}', 3), DB_NAME()) = DB_NAME()"
)
BINARY_SOURCE_BASES: frozenset[str] = frozenset(
    {"binary", "image", "rowversion", "timestamp", "varbinary"}
)
TEXT_CAST_PRESERVING_BASES: frozenset[str] = frozenset({"nchar", "nvarchar"})
FIXED_LENGTH_TEXT_BASES: frozenset[str] = frozenset({"char", "nchar"})
UNBOUNDED_TEXT_LENGTH: str = "(max)"
STORED_LENGTH_TEXT_TYPES: frozenset[str] = frozenset({"char", "nchar", "nvarchar", "varchar"})
DIFF_DATETIME_PRECISION_TYPES: frozenset[str] = frozenset({"datetime2", "datetimeoffset", "time"})
DIFF_NUMERIC_PRECISION_TYPES: frozenset[str] = frozenset({"decimal", "numeric"})
DIFF_UNSUPPORTED_COMPARISON_TYPES: frozenset[str] = frozenset(
    {"geography", "geometry", "hierarchyid", "image", "ntext", "text", "xml"}
)
INFORMATION_SCHEMA_NULLABLE_VALUE: str = "YES"
INTEGER_TYPE_TOKEN: str = "INT"
USER_TABLE_OBJECT_TYPE: str = "U"
ISO8601_CONVERT_STYLE: int = 126
DRIVER_PREFIX: str = "MSSQL-Python|"
PROGRAM_NAME_CHARACTERS: int = 128 - len(DRIVER_PREFIX)
RUN_SESSION_PREFIX: str = f"{DRIVER_PREFIX}sqlbuild-"
SEES_ALL_SESSIONS_SQL: str = (
    "SELECT CASE WHEN HAS_PERMS_BY_NAME(NULL, NULL, 'VIEW SERVER STATE') = 1 THEN 1 "
    "WHEN SERVERPROPERTY('EngineEdition') = 5 "
    "AND HAS_PERMS_BY_NAME(DB_NAME(), 'DATABASE', 'VIEW DATABASE STATE') = 1 THEN 1 ELSE 0 END"
)
SEES_ALL_SESSIONS_VALUE: str = "1"
HIDDEN_SESSIONS_MESSAGE: str = (
    "without VIEW SERVER STATE this run process sees only its own sessions; grant it, with ALTER "
    "ANY CONNECTION to end them, to this run process's login"
)
RUN_SESSIONS_SQL: str = (
    "SELECT session_id FROM sys.dm_exec_sessions "
    "WHERE program_name = N'{program_name}' AND session_id <> @@SPID"
)
KILL_SESSION_SQL: str = "KILL {session_id}"
ENDED_SESSION_ERROR: int = 6106
CREATE_RACE_CONFLICTS: tuple[str, ...] = (
    "there is already an object named",
    "an index or statistics with name",
)
INDEX_FIELD: str = "index"
TABLE_INDEX_KEY: str = "table_index"
HEAP_INDEX: str = "heap"
COLUMNSTORE_INDEX: str = "clustered_columnstore"
COLUMNSTORE_INDEX_NAME: str = "sqb_columnstore"
COLUMNSTORE_REFUSAL_CODE: str = "A720"
COLUMNSTORE_REFUSAL_ERRORS: frozenset[int] = frozenset({35315, 35338, 35343, 35464, 40536})
SCHEMA_AND_NAME_PARTS: int = 2

SQLSERVER_DATETIME_FORMS: dict[str, str] = {
    "date": "CAST(N{} AS DATE)",
    "timestamp": "CAST(N{} AS DATETIME2(6))",
    "timestamptz": "CAST(N{} AS DATETIMEOFFSET(6))",
}
