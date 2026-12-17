"""The decimal precision and scale that hold the values of two decimal types."""

from sqlbuild.adapter.contract.models import NormalizedType
from sqlbuild.adapter.contract.types import TypeDialect, TypeFamily
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type


def decimal_union(
    *, stored: str, incoming: str, dialect: TypeDialect | str | None
) -> tuple[int, int] | None:
    """`(precision, scale)` keeping the larger integer digits and scale, or None unless both are
    decimals of known precision and scale. The precision may exceed what the warehouse allows."""

    left: NormalizedType = normalize_type(type_sql=stored, dialect=dialect)
    right: NormalizedType = normalize_type(type_sql=incoming, dialect=dialect)
    parts: list[tuple[int, int]] = []
    shape: NormalizedType
    for shape in (left, right):
        if shape.family != TypeFamily.DECIMAL or shape.precision is None or shape.scale is None:
            return None
        parts.append((shape.precision, shape.scale))
    scale: int = max(scale for _, scale in parts)
    return max(precision - part_scale for precision, part_scale in parts) + scale, scale
