"""Whether casting incoming text to a stored text type can silently change characters."""

from sqlbuild.adapter.contract.types import TypeDialect, TypeFamily
from sqlbuild.adapter.type_system.constants import SILENT_TEXT_CAST_DIALECTS
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.adapter.type_system.main.type_holds import type_holds


def text_cast_truncates(
    *, target_type: str, delta_type: str, dialect: TypeDialect | str | None
) -> bool:
    """Whether casting `delta_type` text to `target_type` may cut or replace characters silently."""

    return (
        str(dialect) in SILENT_TEXT_CAST_DIALECTS
        and normalize_type(type_sql=target_type, dialect=dialect).family == TypeFamily.STRING
        and normalize_type(type_sql=delta_type, dialect=dialect).family == TypeFamily.STRING
        and not type_holds(target_type=target_type, delta_type=delta_type, dialect=dialect)
    )
