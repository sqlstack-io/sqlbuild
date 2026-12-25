"""Whether casting incoming text to a stored text type can silently change characters."""

from sqlbuild.adapter.contract.types import TypeDialect
from sqlbuild.adapter.type_system.constants import SILENT_TEXT_CAST_DIALECTS
from sqlbuild.adapter.type_system.main.text_retyped import text_retyped
from sqlbuild.adapter.type_system.main.type_holds import type_holds


def text_cast_truncates(
    *, target_type: str, delta_type: str, dialect: TypeDialect | str | None
) -> bool:
    """Whether casting `delta_type` text to `target_type` may cut or replace characters silently."""

    return (
        str(dialect) in SILENT_TEXT_CAST_DIALECTS
        and text_retyped(target_type=target_type, delta_type=delta_type, dialect=dialect)
        and not type_holds(target_type=target_type, delta_type=delta_type, dialect=dialect)
    )
