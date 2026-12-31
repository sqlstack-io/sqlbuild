"""PostgreSQL adapter constants."""

TABLE_FUNCTION_RETURN_TYPE: str = "TABLE"
ROW_COUNT_RELATION_KINDS: frozenset[str] = frozenset({"r", "m"})
TRANSACTION_OPEN_STATUS: str = "INTRANS"
TEMPORARY_TEST_FUNCTIONS_KEY: str = "temporary_test_functions"
APPLICATION_NAME_KEY: str = "application_name"
APPLICATION_NAME_BYTES: int = 63
APPLICATION_NAME_VARIABLE: str = "PGAPPNAME"
CONNINFO_KEY: str = "conninfo"
CONNECT_TIMEOUT_KEY: str = "connect_timeout"
CONNECT_TIMEOUT_VARIABLE: str = "PGCONNECT_TIMEOUT"
SERVICE_KEY: str = "service"
SERVICE_VARIABLE: str = "PGSERVICE"
DEFAULT_CONNECT_TIMEOUT_SECONDS: int = 30
RUN_SESSION_PREFIX: str = "sqlbuild-"
RUN_BACKENDS_SQL: str = (
    "SELECT pid, state FROM pg_stat_activity WHERE pid <> pg_backend_pid() "
    "AND (application_name = '{tag}' OR right(application_name, {suffix_length}) = ' {tag}')"
)
RUNNING_BACKEND_STATE: str = "active"
CANCEL_BACKEND_SQL: str = "SELECT pg_cancel_backend({pid})"
HIDDEN_BACKENDS_MESSAGE: str = (
    "this run process can't see what {count} of its sessions are running; grant pg_read_all_stats "
    "and pg_signal_backend to this run process's role, or run with the same credentials"
)
STATE_DDL_SQL: str = (
    "DO $sqlbuild{n}$ BEGIN "
    "PERFORM pg_advisory_xact_lock(hashtext('sqlbuild'), "
    "hashtext($sqlbuild_key{n}${key}$sqlbuild_key{n}$)); "
    "EXECUTE $sqlbuild_ddl{n}${sql}$sqlbuild_ddl{n}$; "
    "END $sqlbuild{n}$"
)
STATE_DDL_TAGS: tuple[str, ...] = ("$sqlbuild{n}$", "$sqlbuild_key{n}$", "$sqlbuild_ddl{n}$")
ROLE_KEY: str = "role"
SSH_KEY: str = "ssh"
AUTOCOMMIT_KEY: str = "autocommit"
SSH_CODE: str = "A402"
AUTOCOMMIT_CODE: str = "A403"
ROLE_CASE_CODE: str = "A404"
ROLE_EXISTS_SQL: str = "SELECT 1 FROM pg_roles WHERE rolname = {}"
LOGIN_ROLE_SQL: str = "SET ROLE NONE"
