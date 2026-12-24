"""Whether a stored column type holds every value of an incoming column type."""

from sqlbuild.adapter.contract.models import NormalizedType
from sqlbuild.adapter.contract.types import TypeDialect, TypeFamily
from sqlbuild.adapter.type_system.constants import (
    NATIONAL_TEXT_DIALECT,
    NATIONAL_TEXT_PREFIXES,
    NULLABLE_TYPE_MARK,
)
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.adapter.type_system.main.types_equal import types_equal


def type_holds(*, target_type: str, delta_type: str, dialect: TypeDialect | str | None) -> bool:
    """Whether `target_type` holds `delta_type`: the same type, or text that fits unwidened."""

    if types_equal(left=target_type, right=delta_type, dialect=dialect):
        return True
    target: NormalizedType = normalize_type(type_sql=target_type, dialect=dialect)
    delta: NormalizedType = normalize_type(type_sql=delta_type, dialect=dialect)
    if target.family != TypeFamily.STRING or delta.family != TypeFamily.STRING:
        return False
    if _widens(
        delta=delta_type, target=target_type, national=str(dialect) == NATIONAL_TEXT_DIALECT
    ):
        return False
    if target.length is None:
        return True
    if delta.length is None:
        return False
    return delta.length <= target.length


def _widens(*, delta: str, target: str, national: bool) -> bool:
    """Whether `delta` text holds NULL, or national text where that differs, unlike `target`."""

    delta_text: str = "".join(delta.upper().split())
    target_text: str = "".join(target.upper().split())
    return (NULLABLE_TYPE_MARK in delta_text and NULLABLE_TYPE_MARK not in target_text) or (
        national
        and delta_text.startswith(NATIONAL_TEXT_PREFIXES)
        and not target_text.startswith(NATIONAL_TEXT_PREFIXES)
    )
