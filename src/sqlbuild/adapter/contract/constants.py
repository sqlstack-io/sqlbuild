"""Adapter constants."""

import re

INTEGER_TYPE_TOKEN: str = "INT"
TYPED_OBJECT_ENTRY_PART_COUNT: int = 2
TABLE_RELATION_TYPE_NAMES: frozenset[str] = frozenset(
    {"base table", "table", "managed", "external"}
)
VIEW_RELATION_TYPE_NAMES: frozenset[str] = frozenset({"view", "base view"})
DIFF_LEFT_SIDE: str = "left"
DIFF_RIGHT_SIDE: str = "right"
QUALIFIED_NAME_SEPARATOR: str = "."
OWNER_PRIVILEGE: str = "OWNERSHIP"
PYTHON_INIT_FILE_NAME: str = "__init__.py"
PYTHON_IDENTIFIER_REPLACEMENT: str = "_"

SNAPSHOT_VERSION_START_COLUMN: str = "__version_start"
DUCKDB_NOT_FOUND_ERROR_CLASS_NAMES: frozenset[str] = frozenset(
    {"CatalogException", "BinderException"}
)
DUCKDB_MISSING_OBJECT_MARKER: str = "does not exist"
DUCKDB_INTERNAL_ERROR_CLASS_NAME: str = "InternalException"
CANCELLABLE_DURATION_LIMIT_SECONDS: int = 2_147_483
UNSUPPORTED_RELATION_USAGE_REASON: str = "unsupported adapter"

DUCKDB_STORAGE_VERSION_KEY: str = "storage_compatibility_version"
LATEST_DUCKDB_STORAGE_VERSION: str = "latest"
DUCKDB_UTC_TIME_ZONE_SQL: str = "SET GLOBAL TimeZone = 'UTC'"
DUCKDB_DATABASE_KEY: str = "database"
DUCKDB_MEMORY_DATABASE: str = ":memory:"
DUCKDB_MISSING_DATABASE_CODE: str = "A701"
DUCKDB_INVALIDATED_PATTERN: str = r'Database "([^"]+)" has been invalidated'
DUCKDB_ATTACH_TYPE: str = "duckdb"
QUOTED_IDENTIFIER_DELIMITER: str = '"'
MIN_QUOTED_IDENTIFIER_LENGTH: int = 3

LOWEST_TIMESTAMP_CURSOR: str = "0001-01-01 00:00:00"
HIGHEST_TIMESTAMP_CURSOR: str = "9999-12-31 23:59:59.999999"
LOWEST_INTEGER_CURSOR: str = str(-(2**63))
HIGHEST_INTEGER_CURSOR: str = str(2**63 - 1)
PHYSICAL_STORAGE_CONFIG_KEY: str = "physical_storage"
KEY_MATCH: str = "{target} = {source}"
NULL_SAFE_KEY_MATCH: str = "({target} = {source} OR ({target} IS NULL AND {source} IS NULL))"

RUN_STATEMENTS_CONFIRM_SECONDS: float = 60.0
RUN_STATEMENTS_POLL_SECONDS: float = 2.0
RUN_ID_PATTERN: re.Pattern[str] = re.compile(r"[A-Za-z0-9_-]+")
UNRECORDED_PRINCIPAL: str = "an unrecorded user"
SAME_CREDENTIALS_REMEDY: str = "Run with the same credentials."
UNTAGGED_STATEMENTS_MESSAGE: str = (
    "the run sent {count} without its tag after the warehouse rejected the tag, and untagged "
    "statements can't be found to cancel"
)
REMOTE_DATABASES_SQL: str = (
    "SELECT count(*) FROM duckdb_databases() WHERE NOT internal "
    "AND (type NOT IN ('duckdb', 'sqlite') OR coalesce(path, '') LIKE 'md:%')"
)
REMOTE_DATABASES_MESSAGE: str = (
    "{count} attached databases run statements outside this process, which can't be found by run"
)
FOREIGN_KEY_NAME_PREFIX: str = "sqb_fk_"
IDEMPOTENT_CREATE_PATTERN: re.Pattern[str] = re.compile(
    r"\A(?:\s*(?:--[^\n]*(?:\n|\Z)|/\*.*?\*/))*\s*"
    r"(?:IF\s+NOT\s+EXISTS\s*\(|CREATE\s+(?:UNIQUE\s+)?(?:SCHEMA|DATABASE|TABLE|INDEX)\s+IF\s+NOT\s+EXISTS\b)",
    re.IGNORECASE | re.DOTALL,
)
CREATE_RACE_ATTEMPTS: int = 4
CREATE_RACE_PAUSE_SECONDS: float = 0.1
DUCKDB_CREATE_RACE_CONFLICTS: tuple[str, ...] = ("write-write conflict",)
STATEMENT_SEPARATOR: str = ";"

# Date and timestamp constants: each kind's SQL, with `{}` taking the quoted ISO text.
ANSI_DATETIME_FORMS: dict[str, str] = {
    "date": "DATE {}",
    "timestamp": "TIMESTAMP {}",
    "timestamptz": "TIMESTAMP WITH TIME ZONE {}",
}
