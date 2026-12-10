"""The code a load whose plan leaves out a source's table fails with."""

MISSING_LOAD_TABLE_CODE: str = "S304"
PLAN_ERRORS_HEADING: str = "Errors ("

# A connection's SQLLoad `load_method`: how its warehouse reads a `load:`'s files.
LOAD_METHOD_KEY: str = "load_method"
