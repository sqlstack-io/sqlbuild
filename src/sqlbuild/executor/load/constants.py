"""Constants for source loader execution."""

from datetime import date
from decimal import Decimal

LOADER_RELATION_QUALIFIER_SEPARATOR: str = "."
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
