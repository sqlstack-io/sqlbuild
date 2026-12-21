"""The attribution every warehouse statement carries: invocation, run and resource."""

from __future__ import annotations

from collections.abc import Callable, Iterator, Mapping
from contextlib import contextmanager
from contextvars import ContextVar, Token
from types import MappingProxyType
from typing import cast

from sqlbuild._native import SQLBUILD_QUERY_TAG_APP, CostContext
from sqlbuild.cost.models import CostResourceContext
from sqlbuild.runtime.observability.main.current_execution_identity import (
    current_execution_identity,
)
from sqlbuild.runtime.observability.models import ExecutionIdentity

_SESSION_NAME_PREFIX: str = "sqlbuild"
_PRINTABLE_ASCII_FIRST: str = " "
_PRINTABLE_ASCII_LAST: str = "~"
_ESCAPED_BYTE_WIDTH: int = 4
_INTEGRATION_KEY: str = "integration"
_JOB_NAME_KEY: str = "job_name"
_CLONE_TARGET_ARGUMENT: str = "to_target"
_TARGET_ARGUMENT: str = "target"
_COMMAND_ARGUMENT: str = "command"

_INVOCATION_TAGS: ContextVar[Mapping[str, str]] = ContextVar(
    "sqlbuild_invocation_query_tags", default=MappingProxyType({})
)
_UNTAGGED_LISTENER: ContextVar[Callable[[], None] | None] = ContextVar(
    "sqlbuild_untagged_statement_listener", default=None
)


_USER_QUERY_TAG: ContextVar[str | None] = ContextVar("sqlbuild_user_query_tag", default=None)
_USER_TAG_KEY: str = "user"


@contextmanager
def invocation_tags_scope(
    *,
    command: str | None = None,
    target: str | None = None,
    args: object = None,
    external_context: Mapping[str, object] | None = None,
    untagged_listener: Callable[[], None] | None = None,
) -> Iterator[Mapping[str, str]]:
    """Install statement tags and the untagged listener; a nested scope keeps what it omits."""

    candidates: dict[str, object] = {
        "command": command or getattr(args, _COMMAND_ARGUMENT, None),
        "target": getattr(args, _CLONE_TARGET_ARGUMENT, None)
        or target
        or getattr(args, _TARGET_ARGUMENT, None),
        "job": _job_name(external_context or {}),
    }
    tags: dict[str, str] = {
        **_INVOCATION_TAGS.get(),
        **{key: str(value) for key, value in candidates.items() if value},
    }
    token: Token[Mapping[str, str]] = _INVOCATION_TAGS.set(MappingProxyType(tags))
    listener: Token[Callable[[], None] | None] = _UNTAGGED_LISTENER.set(
        untagged_listener or _UNTAGGED_LISTENER.get()
    )
    try:
        yield _INVOCATION_TAGS.get()
    finally:
        _UNTAGGED_LISTENER.reset(listener)
        _INVOCATION_TAGS.reset(token)


def untagged_statement_sent() -> None:
    """Tell the scope's listener, if any, that a statement is going without its tag."""

    listener: Callable[[], None] | None = _UNTAGGED_LISTENER.get()
    if listener is not None:
        listener()


@contextmanager
def user_query_tag_scope(*, text: str | None) -> Iterator[str | None]:
    """Name the user's own `query_tag` text on the statements of one node, or none."""

    token: Token[str | None] = _USER_QUERY_TAG.set(text)
    try:
        yield text
    finally:
        _USER_QUERY_TAG.reset(token)


def statement_tags() -> dict[str, str | int]:
    """The current statement's attribution: invocation, and the run and resource when active."""

    tags: dict[str, str | int] = {"app": SQLBUILD_QUERY_TAG_APP, **_INVOCATION_TAGS.get()}
    identity: ExecutionIdentity | None = current_execution_identity()
    if identity is not None:
        tags["invocation_id"] = identity.invocation_id
        if identity.run_id:
            tags["run_id"] = identity.run_id
    context: CostResourceContext | None = CostContext.current()
    if context is not None:
        tags.update(
            run_id=context.run_id,
            resource_type=context.resource_type,
            resource_name=context.resource_name,
            phase=context.phase,
            attempt=context.attempt,
        )
    user_tag: str | None = _USER_QUERY_TAG.get()
    if user_tag:
        tags[_USER_TAG_KEY] = user_tag
    return tags


def session_name(*, user_name: str | None, limit: int) -> str:
    """`sqlbuild-<run>` after the user's name within `limit` stored bytes; only the name is cut."""

    owner: str | None = statement_owner()
    tag: str = _SESSION_NAME_PREFIX if owner is None else f"{_SESSION_NAME_PREFIX}-{owner}"
    tag = tag.encode()[:limit].decode(errors="ignore")
    if not user_name:
        return tag
    room: int = limit - len(tag.encode()) - 1
    if room <= 0:
        return tag
    return f"{_fitting_prefix(user_name=user_name, room=room)} {tag}"


def _fitting_prefix(*, user_name: str, room: int) -> str:
    """The longest start of `user_name` within `room` bytes once Postgres escapes it."""

    kept: list[str] = []
    used: int = 0
    for character in user_name:
        used += _stored_width(character)
        if used > room:
            break
        kept.append(character)
    return "".join(kept)


def _stored_width(character: str) -> int:
    """Bytes a character takes in a session name; Postgres 16 escapes others as `\\xhh`."""

    if _PRINTABLE_ASCII_FIRST <= character <= _PRINTABLE_ASCII_LAST:
        return 1
    return _ESCAPED_BYTE_WIDTH * len(character.encode())


def statement_owner() -> str | None:
    """The run a statement belongs to, or its invocation outside a run."""

    tags: dict[str, str | int] = statement_tags()
    owner: str | int | None = tags.get("run_id") or tags.get("invocation_id")
    return None if owner is None else str(owner)


def _job_name(external_context: Mapping[str, object]) -> str | None:
    integration: object | None = external_context.get(_INTEGRATION_KEY)
    if not isinstance(integration, Mapping):
        return None
    job: object | None = cast("Mapping[str, object]", integration).get(_JOB_NAME_KEY)
    return job if isinstance(job, str) and job else None
