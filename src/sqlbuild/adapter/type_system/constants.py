"""Names shared by the Python and native type normalization."""

TYPE_NORMALIZATION_LOGGER_NAME: str = "sqlbuild.adapter"
TYPE_PARSE_FALLBACK_MESSAGE: str = "type normalization parse failed; falling back"
MAX_DECIMAL_PRECISION: int = 38

BARE_TEXT_DECLARATIONS: frozenset[str] = frozenset({"VARCHAR", "STRING", "TEXT"})
