"""PostgreSQL adapter constants."""

TABLE_FUNCTION_RETURN_TYPE: str = "TABLE"
ROW_COUNT_RELATION_KINDS: frozenset[str] = frozenset({"r", "m"})
TRANSACTION_OPEN_STATUS: str = "INTRANS"
TEMPORARY_TEST_FUNCTIONS_KEY: str = "temporary_test_functions"
APPLICATION_NAME_KEY: str = "application_name"
APPLICATION_NAME_BYTES: int = 63
APPLICATION_NAME_VARIABLE: str = "PGAPPNAME"
CONNINFO_KEY: str = "conninfo"
