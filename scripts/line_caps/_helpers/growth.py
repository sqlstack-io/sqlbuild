"""Whether one change's allowances match the growth it causes, with no slack."""

from __future__ import annotations

from pathlib import Path

from scripts.line_caps._helpers.revisions import changed_since
from scripts.line_caps.models import Allowance, CapChange


def growth_errors(change: CapChange) -> tuple[str, ...]:
    """What is wrong with how one change grows the capped crates or raises their caps."""
    errors: list[str] = []
    for cap, head_cap in sorted(change.head_caps.items()):
        base_cap: int = change.base_caps.get(cap, head_cap)
        folded: int = _lines(allowances=change.folded, cap=cap)
        if head_cap - base_cap > folded:
            errors.append(
                f"fensu.toml raises the cap of {cap} by {head_cap - base_cap}, but this change "
                f"folds only {folded} allowance lines into it; add an allowance file instead"
            )
        if cap not in change.head_counts or cap not in change.base_counts:
            continue
        growth: int = change.head_counts[cap] - change.base_counts[cap]
        allowed: int = _lines(allowances=change.added, cap=cap)
        if not change.exact:
            if growth > allowed:
                errors.append(
                    f"{cap} grows by {growth} code lines in this merge group, but its allowances "
                    f"give only {allowed}"
                )
            continue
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


def measured_caps(
    *, root: Path, base: str, caps: dict[str, int], added: tuple[Allowance, ...]
) -> tuple[str, ...]:
    """The capped crates this change grows by allowance or touches since the base."""
    grown: set[str] = {allowance.cap for allowance in added}
    measured: list[str] = []
    for cap in caps:
        crate: str = str(Path(cap).parent)
        if cap in grown or changed_since(root=root, commit=base, paths=(crate,)):
            measured.append(cap)
    return tuple(measured)


def _lines(*, allowances: tuple[Allowance, ...], cap: str) -> int:
    return sum(allowance.lines for allowance in allowances if allowance.cap == cap)
