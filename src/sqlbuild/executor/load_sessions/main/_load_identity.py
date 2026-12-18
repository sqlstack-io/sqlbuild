"""Whom a load's connection signs in as, as its refusals name it."""

from __future__ import annotations

from sqlbuild.executor.load_sessions.constants import IDENTITY_KEYS, ROLE_KEY


def load_identity(*, connection_config: dict[str, object]) -> str:
    """`role: <name>`, else `user: <name>`, for whom the connection's config signs in as."""

    for key in IDENTITY_KEYS:
        value: object = connection_config.get(key)
        if isinstance(value, str) and value:
            return f"{ROLE_KEY if key == ROLE_KEY else 'user'}: {value}"
    return "role: the connection's default"
