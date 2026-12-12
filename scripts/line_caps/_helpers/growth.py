"""Whether one change's allowances match the growth it causes, with no slack."""

from __future__ import annotations

from scripts.line_caps.models import Allowance, CapChange


def growth_errors(change: CapChange) -> tuple[str, ...]:
    """What is wrong with how one change grows the capped crates or raises their caps."""
    errors: list[str] = []
    for cap, head_cap in sorted(change.head_caps.items()):
        base_cap: int = change.base_caps.get(cap, head_cap)
        folded: int = _lines(change.folded, cap)
        if head_cap - base_cap > folded:
            errors.append(
                f"fensu.toml raises the cap of {cap} by {head_cap - base_cap}, but this change "
                f"folds only {folded} allowance lines into it; add an allowance file instead"
            )
        if cap not in change.head_counts or cap not in change.base_counts:
            continue
        growth: int = change.head_counts[cap] - change.base_counts[cap]
        allowed: int = _lines(change.added, cap)
        if growth > 0 and allowed != growth:
            errors.append(
                f"{cap} grows by {growth} code lines, but this change's allowances give "
                f"{allowed}; set them to exactly {growth}"
            )
        elif growth <= 0 and allowed > 0:
            errors.append(
                f"{cap} grows by {growth} code lines, but this change adds an allowance of "
                f"{allowed}; remove it"
            )
    return tuple(errors)


def _lines(allowances: tuple[Allowance, ...], cap: str) -> int:
    return sum(allowance.lines for allowance in allowances if allowance.cap == cap)
