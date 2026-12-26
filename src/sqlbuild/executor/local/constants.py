"""Where tests and scenarios run, SQLBuild's own reasons, and the SQLBabel vocabulary they read."""

from __future__ import annotations

RUN_ON_LOCAL: str = "local"
RUN_ON_WAREHOUSE: str = "warehouse"

LOCAL_DIALECT: str = "duckdb"
CONVERTED_DIALECT: str = "snowflake"

DIALECT_REASON_CATEGORY: str = "dialect"
FUNCTION_REASON_CATEGORY: str = "project function"
SQLBABEL_FUNCTION_CATEGORY: str = "SQLBabel function"
RELATION_REASON_CATEGORY: str = "warehouse relation"
SEED_TYPE_REASON_CATEGORY: str = "seed type"
SEED_FILE_REASON_CATEGORY: str = "seed file"
SQLBABEL_PANIC_CATEGORY: str = "SQLBabel bug"
SQLBABEL_PANIC_REASON: str = (
    "SQLBabel panicked while converting the test's SQL. This is a bug in SQLBabel, not a mistake "
    "in the project's SQL: report it at https://github.com/sqlstack-io/sqlbabel/issues with this "
    "message and the test's SQL"
)
# PyO3 raises a Rust panic as `pyo3_runtime.PanicException`, a `BaseException` no module exports.
PANIC_EXCEPTION_MODULE: str = "pyo3_runtime"
PANIC_EXCEPTION_NAME: str = "PanicException"
UNMOCKED_RELATION_HELP: str = (
    "read it through `__source()` or `__ref()` in the model, and give the test rows for it"
)

SQLBABEL_SOURCES_HELP: str = "a source file of the project (`sources/*.yml`)"
SQLBUILD_SOURCES_HELP: str = "a source file of the project (`sql/sources/`)"
COMMENT_PREFIXES: tuple[str, ...] = ("#", "--")
CALL_OPEN: str = "("
SQLBABEL_ALLOW_HELP: str = (
    r"allow it with (?P<key>\w+) = true under \[testing\.local\] allow in sqlbuild_project\.toml"
)
SQLBUILD_ALLOW_HELP: str = (
    "allow it for local tests in sqlbuild_project.toml with "
    "`[testing.local] allow = {{ {key} = true }}`"
)

TIMEZONE_PARAMETER: str = "TIMEZONE"
SESSION_PARAMETERS_KEY: str = "session_parameters"
UTC_TIME_ZONE: str = "UTC"
DUCKDB_27205_SESSION_SQL: str = "SET disabled_optimizers = 'statistics_propagation'"
LOCAL_SESSION_SQL: tuple[str, ...] = (f"SET TimeZone = '{UTC_TIME_ZONE}'", DUCKDB_27205_SESSION_SQL)

STATEMENT_CONSTRUCT: str = "statement"

LOCAL_ALLOW_LOCATION: str = "[testing.local] allow in sqlbuild_project.toml"
LOCAL_OVERRIDES_DIR: str = "tests/overrides"
OVERRIDE_FILE_PATTERN: str = "*.sql"
USER_OVERRIDE_DIFFERENCE: str = "user_override"
FUNCTION_CONSTRUCT_PREFIX: str = "fn:"
ALLOWED_LABEL: str = "allowed"
OVERRIDE_LABEL: str = "override"
LOCAL_INPUTS_CHECK_SQL: str = "SELECT 1 AS checked"

CONVERSION_CACHE_DIR: str = "target/sqlbabel-cache"
CONVERSION_CACHE_INDEX: str = "used.json"
CONVERSION_CACHE_LIFETIME_SECONDS: float = 7 * 24 * 60 * 60

CANNOT_RUN_LOCALLY_CODE: str = "T007"
CANNOT_RUN_LOCALLY_HELP: str = "Run this test on the warehouse with --run-on warehouse."
GUARD_CATEGORY: str = "SQLBabel guard"
DUCKDB_ERROR_CATEGORY: str = "DuckDB internal error"

GENERATED_SQL_NOTE: str = (
    "SQLBuild wrote this construct in the comparison it generates for the test, not in the "
    "project's SQL"
)
SQLBABEL_PREFIX: str = "__SQLBABEL_"
