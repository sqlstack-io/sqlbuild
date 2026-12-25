"""Names shared by the Python and native type normalization."""

TYPE_NORMALIZATION_LOGGER_NAME: str = "sqlbuild.adapter"
TYPE_PARSE_FALLBACK_MESSAGE: str = "type normalization parse failed; falling back"
MAX_DECIMAL_PRECISION: int = 38

BARE_TEXT_DECLARATIONS: frozenset[str] = frozenset({"VARCHAR", "STRING", "TEXT"})
STORED_TEXT_BASES: frozenset[str] = frozenset(
    {"char", "nchar", "ntext", "nvarchar", "text", "varchar"}
)
NULLABLE_TYPE_MARK: str = "NULLABLE("
NATIONAL_TEXT_DIALECT: str = "tsql"
SILENT_TEXT_CAST_DIALECTS: frozenset[str] = frozenset({"tsql"})
NATIONAL_TEXT_PREFIXES: tuple[str, ...] = ("NATIONAL", "NCHAR", "NTEXT", "NVARCHAR")
