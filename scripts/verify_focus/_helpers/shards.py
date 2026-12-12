"""Read the DuckDB E2E shards' test paths from the Makefile and match changed paths to them."""

from __future__ import annotations

import re

from scripts.verify_focus.constants import GUARDED_CODE, SHARDS


def shard_paths(makefile_text: str) -> dict[str, tuple[str, ...]]:
    """Each shard's test paths, read from its `NAME := path \\` variable in the Makefile."""
    joined: str = re.sub(r"\\\n", " ", makefile_text)
    paths: dict[str, tuple[str, ...]] = {}
    for name, _target, variable in SHARDS:
        match = re.search(rf"^{variable} :=(.*)$", joined, flags=re.MULTILINE)
        if match is None:
            raise ValueError(f"the Makefile defines no {variable}")
        paths[name] = tuple(part for part in match.group(1).split() if not part.startswith("$"))
    return paths


def focused_shards(
    *, changed: tuple[str, ...], paths: dict[str, tuple[str, ...]]
) -> tuple[str, ...]:
    """The shards whose own tests or guarded product code the change touches, in shard order."""
    return tuple(
        name
        for name, _target, _variable in SHARDS
        if any(
            _under(path, prefix)
            for path in changed
            for prefix in (*paths[name], *GUARDED_CODE.get(name, ()))
        )
    )


def _under(path: str, prefix: str) -> bool:
    return path == prefix.rstrip("/") or path.startswith(f"{prefix.rstrip('/')}/")
