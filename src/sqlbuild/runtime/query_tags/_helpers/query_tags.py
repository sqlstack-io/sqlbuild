"""The attribution every warehouse statement carries: invocation, run and resource."""

from __future__ import annotations

from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from contextvars import ContextVar, Token
from types import MappingProxyType

from sqlbuild._native import SQLBUILD_QUERY_TAG_APP, CostContext
from sqlbuild.cost.models import CostResourceContext
from sqlbuild.runtime.observability.main.current_execution_identity import (
    current_execution_identity,
)
from sqlbuild.runtime.observability.models import ExecutionIdentity

_SESSION_NAME_PREFIX: str = "sqlbuild"
_INTEGRATION_KEY: str = "integration"
_JOB_NAME_KEY: str = "job_name"
_TARGET_ARGUMENT: str = "target"
_COMMAND_ARGUMENT: str = "command"

_INVOCATION_TAGS: ContextVar[Mapping[str, str]] = ContextVar(
    "sqlbuild_invocation_query_tags", default=MappingProxyType({})
)


@contextmanager
def invocation_tags_scope(
    *, args: object, target: str | None, external_context: Mapping[str, object]
) -> Iterator[Mapping[str, str]]:
    """Install the command, target and orchestrated job every statement of an invocation names."""

    candidates: dict[str, object] = {
        "command": getattr(args, _COMMAND_ARGUMENT, None),
        "target": target or getattr(args, _TARGET_ARGUMENT, None),
        "job": _job_name(external_context),
    }
    tags: dict[str, str] = {key: str(value) for key, value in candidates.items() if value}
    token: Token[Mapping[str, str]] = _INVOCATION_TAGS.set(MappingProxyType(tags))
    try:
        yield _INVOCATION_TAGS.get()
    finally:
        _INVOCATION_TAGS.reset(token)


def statement_tags() -> dict[str, str | int]:
    """The current statement's attribution; the run is the invocation's when no run is active."""

    tags: dict[str, str | int] = {"app": SQLBUILD_QUERY_TAG_APP, **_INVOCATION_TAGS.get()}
    context: CostResourceContext | None = CostContext.current()
    if context is not None:
        tags.update(
            run_id=context.run_id,
            resource_type=context.resource_type,
            resource_name=context.resource_name,
            phase=context.phase,
            attempt=context.attempt,
        )
        return tags
    identity: ExecutionIdentity | None = current_execution_identity()
    if identity is not None:
        tags["run_id"] = identity.run_id or identity.invocation_id
    return tags


def session_name(*, user_name: str | None, limit: int) -> str:
    """`sqlbuild-<run>` after the user's name within `limit` bytes; only their name is cut."""

    run: str | int | None = statement_tags().get("run_id")
    tag: str = _SESSION_NAME_PREFIX if run is None else f"{_SESSION_NAME_PREFIX}-{run}"
    tag = tag.encode()[:limit].decode(errors="ignore")
    if not user_name:
        return tag
    room: int = limit - len(tag.encode()) - 1
    if room <= 0:
        return tag
    kept: str = user_name.encode()[:room].decode(errors="ignore")
    return f"{kept} {tag}"


def _job_name(external_context: Mapping[str, object]) -> str | None:
    integration: object | None = external_context.get(_INTEGRATION_KEY)
    if not isinstance(integration, Mapping):
        return None
    job: object | None = integration.get(_JOB_NAME_KEY)
    return job if isinstance(job, str) and job else None
