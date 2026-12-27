"""The reviewed copies SQLBuild keeps."""

from __future__ import annotations

import tomllib
from pathlib import Path
from typing import Any

from scripts.dagnet_copies.constants import ALLOWED_FIELDS, ALLOWED_TABLE
from scripts.dagnet_copies.models import Allowed


def read_allowed(path: Path) -> tuple[list[Allowed], list[str]]:
    """The allow-list's entries, and an error for each entry without a path, function or reason."""
    entries: list[Allowed] = []
    errors: list[str] = []
    listed: list[dict[str, Any]] = tomllib.loads(path.read_text(encoding="utf-8")).get(
        ALLOWED_TABLE, []
    )
    for number, entry in enumerate(listed, start=1):
        fields: dict[str, str] = {key: str(entry.get(key, "")).strip() for key in ALLOWED_FIELDS}
        missing: list[str] = [key for key, value in fields.items() if not value]
        if missing:
            errors.append(f"allowed entry {number} needs {', '.join(missing)}")
            continue
        entries.append(Allowed(**fields))
    return entries, errors
