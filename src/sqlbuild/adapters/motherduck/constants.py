"""MotherDuck adapter constants."""

EMPTY_CONNECTION_VALUE: str = ""
URI_QUERY_SEPARATOR: str = "?"
URI_ADDITIONAL_PARAMETER_SEPARATOR: str = "&"
# How the extension refuses a DuckDB version, in its older and current wording.
MOTHERDUCK_UNSUPPORTED_DUCKDB_PATTERN: str = (
    r"DuckDB version \(v[^)]*\) is not (?:yet )?supported by MotherDuck"
)
MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP: str = (
    "SQLBuild pins DuckDB 2.0.1, which MotherDuck's extension loads on. Reinstall SQLBuild so its "
    "environment has that DuckDB, or upgrade SQLBuild if MotherDuck now needs a newer one."
)
