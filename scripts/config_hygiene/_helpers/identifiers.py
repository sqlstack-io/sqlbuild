"""Issue-tracker identifiers in tracked configuration text."""

from __future__ import annotations

from pathlib import Path

from scripts.config_hygiene.constants import CHECKED_FILES, TRACKER_ID_PATTERN


def tracker_id_lines(text: str) -> tuple[int, ...]:
    """The 1-based numbers of the lines that cite an issue-tracker identifier."""
    return tuple(
        number
        for number, line in enumerate(text.splitlines(), start=1)
        if TRACKER_ID_PATTERN.search(line)
    )


def get_config_hygiene_errors(root: Path) -> tuple[str, ...]:
    """One error per checked file line citing a tracker identifier, without repeating it."""
    errors: list[str] = []
    name: str
    for name in CHECKED_FILES:
        errors.extend(
            f"{name}:{number} cites an issue-tracker identifier; describe the change in plain words"
            for number in tracker_id_lines((root / name).read_text(encoding="utf-8"))
        )
    return tuple(errors)
