"""Codes that mean more than one thing: a second docs row, or a constant under a new name."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping

from scripts.diagnostic_codes.models import CodeDefinition, SharedCode

_CHOOSE: str = (
    "pick a new code if it means something new, or give every copy of the same meaning "
    "one constant name, or refer to the existing constant instead of repeating the code"
)


def code_errors(
    *,
    definitions: tuple[CodeDefinition, ...],
    rows: tuple[CodeDefinition, ...],
    shared: Mapping[str, SharedCode],
) -> tuple[str, ...]:
    """Each docs code with a second row, each new shared code, and each stale shared entry."""
    errors: list[str] = []
    for code, found in sorted(_by_code(rows).items()):
        if len(found) > 1:
            errors.append(
                f"{code} has {len(found)} rows in the docs code tables "
                f"({', '.join(row.location for row in found)}): document each code once, "
                "and give a new meaning a new code"
            )
    defined: dict[str, tuple[CodeDefinition, ...]] = _by_code(definitions)
    for code in sorted(set(defined) | set(shared)):
        error: str | None = _shared_error(
            code=code, found=defined.get(code, ()), recorded=shared.get(code)
        )
        if error is not None:
            errors.append(error)
    return tuple(errors)


def _shared_error(
    *, code: str, found: tuple[CodeDefinition, ...], recorded: SharedCode | None
) -> str | None:
    names: frozenset[str] = frozenset(definition.name for definition in found)
    if recorded is None:
        if len(names) <= 1:
            return None
        return f"{code} is defined under {len(names)} names: {_listed(found)}; {_CHOOSE}"
    if len(names) <= 1:
        return (
            f"{code} is recorded as a shared {recorded.kind} but is no longer defined under "
            "more than one name: remove its entry from SHARED_CODES"
        )
    added: frozenset[str] = names - recorded.names
    if added:
        return (
            f"{code} is a shared {recorded.kind} of {', '.join(sorted(recorded.names))} "
            f"and is now also defined as "
            f"{_listed(tuple(item for item in found if item.name in added))}; {_CHOOSE}"
        )
    if names != recorded.names:
        return (
            f"{code} is no longer defined as {', '.join(sorted(recorded.names - names))}: "
            "remove those names from its SHARED_CODES entry"
        )
    return None


def _by_code(items: tuple[CodeDefinition, ...]) -> dict[str, tuple[CodeDefinition, ...]]:
    grouped: defaultdict[str, list[CodeDefinition]] = defaultdict(list)
    for item in items:
        grouped[item.code].append(item)
    return {code: tuple(found) for code, found in grouped.items()}


def _listed(found: tuple[CodeDefinition, ...]) -> str:
    return ", ".join(f"{item.name} ({item.location})" for item in found)
