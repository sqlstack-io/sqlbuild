"""The DuckDB files a sink connection and the build's connection name, and errors without tokens."""

from __future__ import annotations

import os
import re
from typing import cast

from sqlbuild.executor.loads.constants import (
    ATTACH_KEY,
    ATTACH_PATH_KEY,
    REDACTED,
    TOKEN_KEY,
    TOKEN_PARAMETER_PATTERN,
)


def attached_files(*, connection_config: dict[str, object]) -> list[object]:
    """The files the build's connection attaches beside its own database."""

    entries: object = connection_config.get(ATTACH_KEY)
    if not isinstance(entries, list):
        return []
    return [
        cast(dict[str, object], entry).get(ATTACH_PATH_KEY)
        for entry in entries
        if isinstance(entry, dict)
    ]


def one_file(*, left: object, right: object) -> bool:
    """Whether `left` and `right` are paths of one file: the same file when both exist."""

    if not isinstance(left, str) or not isinstance(right, str):
        return False
    if os.path.exists(left) and os.path.exists(right):
        return os.path.samefile(left, right)
    return os.path.realpath(left) == os.path.realpath(right)


def without_token(*, message: str, config: dict[str, object]) -> str:
    """`message` with the connection's access token, alone or as a URL parameter, hidden."""

    hidden: str = re.sub(TOKEN_PARAMETER_PATTERN, rf"\1{REDACTED}", message)
    token: object = config.get(TOKEN_KEY)
    if isinstance(token, str) and token:
        hidden = hidden.replace(token, REDACTED)
    return hidden
