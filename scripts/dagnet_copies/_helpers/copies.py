"""Compare SQLBuild's functions with DagNet's and the allow-list."""

from __future__ import annotations

from pathlib import Path

from scripts.dagnet_copies._helpers.allowed import read_allowed
from scripts.dagnet_copies._helpers.index import near_copies
from scripts.dagnet_copies._helpers.sources import (
    dagnet_functions,
    forwarded_exports,
    sqlbuild_functions,
)
from scripts.dagnet_copies.constants import ALLOWED, RUST, UI
from scripts.dagnet_copies.models import Allowed, Copy


def copy_errors(*, root: Path, dagnet: Path) -> tuple[str, ...]:
    """A line for each unlisted copy, each listed copy that stopped matching, and each bad entry."""
    allowed: list[Allowed]
    errors: list[str]
    allowed, errors = read_allowed(root / ALLOWED)
    our_ui, our_rust = sqlbuild_functions(root)
    their_ui, their_rust = dagnet_functions(dagnet)
    copies: list[Copy] = near_copies(ours=our_ui, theirs=their_ui, language=UI) + near_copies(
        ours=our_rust, theirs=their_rust, language=RUST
    )
    listed: set[tuple[str, str]] = {(entry.path, entry.function) for entry in allowed}
    found: set[tuple[str, str]] = {(copy.copy.path, copy.copy.name) for copy in copies}
    unlisted: list[str] = [
        f"{copy.describe()}; call DagNet's instead, or list it in {ALLOWED} with its reason"
        for copy in copies
        if (copy.copy.path, copy.copy.name) not in listed
    ]
    stale: list[str] = [
        f"{entry.path} {entry.function} no longer copies a DagNet function; "
        f"remove it from {ALLOWED}"
        for entry in allowed
        if (entry.path, entry.function) not in found
    ]
    return (*errors, *unlisted, *stale, *forwarded_exports(root))
