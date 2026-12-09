"""PostgreSQL adapter constants."""

TABLE_FUNCTION_RETURN_TYPE: str = "TABLE"
ROW_COUNT_RELATION_KINDS: frozenset[str] = frozenset({"r", "m"})
TRANSACTION_OPEN_STATUS: str = "INTRANS"
TEMPORARY_TEST_FUNCTIONS_KEY: str = "temporary_test_functions"
APPLICATION_NAME_KEY: str = "application_name"
APPLICATION_NAME_BYTES: int = 63
APPLICATION_NAME_VARIABLE: str = "PGAPPNAME"
CONNINFO_KEY: str = "conninfo"
RUN_SESSION_PREFIX: str = "sqlbuild-"
RUN_BACKENDS_SQL: str = (
    "SELECT pid, state FROM pg_stat_activity WHERE pid <> pg_backend_pid() "
    "AND (application_name = '{tag}' OR right(application_name, {suffix_length}) = ' {tag}')"
)
RUNNING_BACKEND_STATE: str = "active"
CANCEL_BACKEND_SQL: str = "SELECT pg_cancel_backend({pid})"
HIDDEN_BACKENDS_MESSAGE: str = (
    "this worker can't see what {count} of its sessions are running; grant pg_read_all_stats "
    "and pg_signal_backend to this worker's role, or run with the same credentials"
)
