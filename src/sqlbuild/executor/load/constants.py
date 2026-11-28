"""Constants for source loader execution."""

from datetime import date
from decimal import Decimal

LOADER_RELATION_QUALIFIER_SEPARATOR: str = "."
SQLBUILD_CONTEXT_MEMBERS: frozenset[str] = frozenset(
    {
        "adapter",
        "connection_config",
        "destination",
        "destination_database",
        "destination_schema",
        "destination_name",
        "run_id",
        "target",
        "target_config",
        "vars",
        "use_color",
        "providers",
        "result_store",
        "runtime_dir",
        "execute_sql",
        "query",
        "log",
        "progress",
        "skip",
        "result",
        "qualify_name",
        "qualify_in_destination_schema",
        "loader",
        "result_of",
        "results_of",
    }
)
LOADER_SESSION: str = "sqlbuild_warehouse"
INTERMEDIATE_WRITE_STRATEGY: str = "replace"
LOADER_NAMING: str = "source"
NOT_CALLED: object = object()
HTTP_CONTEXT_CLIENTS: frozenset[str] = frozenset({"http"})
TIMESTAMP_TZ_TYPE: str = "timestamp_tz"
TIMESTAMP_NTZ_TYPE: str = "timestamp_ntz"
CURSOR_VALUE_TYPES: tuple[tuple[type, str], ...] = (
    (date, "date"),
    (int, "int"),
    (float, "float"),
    (Decimal, "decimal"),
)
