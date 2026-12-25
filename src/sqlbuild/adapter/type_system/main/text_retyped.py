"""Whether a cast moves text from one text type to another."""

from sqlbuild.adapter.contract.types import TypeDialect, TypeFamily
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.adapter.type_system.main.types_equal import types_equal


def text_retyped(*, target_type: str, delta_type: str, dialect: TypeDialect | str | None) -> bool:
    """Whether `delta_type` and `target_type` are both text and not the same type."""

    return (
        normalize_type(type_sql=target_type, dialect=dialect).family == TypeFamily.STRING
        and normalize_type(type_sql=delta_type, dialect=dialect).family == TypeFamily.STRING
        and not types_equal(left=target_type, right=delta_type, dialect=dialect)
    )
