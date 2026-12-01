"""Constants for source loader execution."""

from datetime import date
from decimal import Decimal

from sqlbuild.adapter.contract.types import TypeFamily

LOADER_RELATION_QUALIFIER_SEPARATOR: str = "."
LOADER_SESSION: str = "sqlbuild_warehouse"
INTERMEDIATE_WRITE_STRATEGY: str = "replace"
LOADER_NAMING: str = "snake_case"
#: An intermediate loader's relation, `__loader__<name>`, keeps its name; snake_case drops the `__`.
INTERMEDIATE_LOADER_NAMING: str = "source"
NOT_CALLED: object = object()
HTTP_CONTEXT_CLIENTS: frozenset[str] = frozenset({"http"})
TIMESTAMP_TZ_TYPE: str = "timestamp_tz"
NATIVE_CURSOR_TYPE_PREFIX: str = "native("
UNKNOWN_CURSOR_TYPE: str = "unknown"
TIMESTAMP_NTZ_TYPE: str = "timestamp_ntz"
CURSOR_VALUE_TYPES: tuple[tuple[type, str], ...] = (
    (date, "date"),
    (int, "int"),
    (float, "float"),
    (Decimal, "decimal"),
)
TIME_CURSOR_FAMILIES: frozenset[TypeFamily] = frozenset(
    {TypeFamily.DATE, TypeFamily.TIMESTAMP, TypeFamily.DATETIME}
)
CURSOR_WINDOW_HELP: str = (
    "give --start-cursor/--end-cursor in the loader's cursor type, or leave its source out "
    "with --exclude"
)
