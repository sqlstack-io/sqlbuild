"""MotherDuck adapter constants."""

EMPTY_CONNECTION_VALUE: str = ""
URI_QUERY_SEPARATOR: str = "?"
URI_ADDITIONAL_PARAMETER_SEPARATOR: str = "&"
# The extension refuses a DuckDB version as "not supported" or "not yet supported" by MotherDuck.
MOTHERDUCK_UNSUPPORTED_DUCKDB_MARKER: str = "supported by MotherDuck"
MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP: str = (
    "SQLBuild pins DuckDB 2.0.1, which MotherDuck's extension loads on. Reinstall SQLBuild so its "
    "environment has that DuckDB, or upgrade SQLBuild if MotherDuck now needs a newer one."
)
