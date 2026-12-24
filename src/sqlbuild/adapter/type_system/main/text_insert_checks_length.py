"""Whether the warehouse's INSERT, not a cast, should check that incoming text fits."""

from sqlbuild.adapter.contract.types import TypeDialect
from sqlbuild.adapter.type_system.constants import NATIONAL_TEXT_PREFIXES
from sqlbuild.adapter.type_system.main.text_cast_truncates import text_cast_truncates


def text_insert_checks_length(
    *, target_type: str, delta_type: str, dialect: TypeDialect | str | None
) -> bool:
    """Whether `delta_type` text differs from `target_type` text only in a length to check."""

    return text_cast_truncates(
        target_type=target_type, delta_type=delta_type, dialect=dialect
    ) and not (_national(delta_type) and not _national(target_type))


def _national(type_sql: str) -> bool:
    return "".join(type_sql.upper().split()).startswith(NATIONAL_TEXT_PREFIXES)
