"""The attribution every warehouse statement carries: invocation, run and resource."""

from __future__ import annotations

from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from contextvars import ContextVar, Token
from types import MappingProxyType

from sqlbuild._native import SQLBUILD_QUERY_TAG_APP, CostContext
from sqlbuild.cost.models import CostResourceContext
from sqlbuild.runtime.observability._helpers.identity import (
    current_execution_identity,
    current_invocation_external_context,
)
from sqlbuild.runtime.observability.models import ExecutionIdentity
from sqlbuild.runtime.observability.types import JSONValue

_INTEGRATION_KEY: str = "integration"
_JOB_NAME_KEY: str = "job_name"

_INVOCATION_TAGS: ContextVar[Mapping[str, str]] = ContextVar(
    "sqlbuild_invocation_query_tags", default=MappingProxyType({})
)


@contextmanager
def invocation_tags_scope(*, command: str, target: str | None) -> Iterator[Mapping[str, str]]:
    """Install the command, target and orchestrated job every statement of an invocation names."""

    tags: dict[str, str] = {"command": command}
    if target:
        tags["target"] = target
    job: str | None = _job_name(current_invocation_external_context())
    if job:
        tags["job"] = job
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


def _job_name(external_context: Mapping[str, JSONValue]) -> str | None:
    integration: JSONValue | None = external_context.get(_INTEGRATION_KEY)
    if not isinstance(integration, Mapping):
        return None
    job: JSONValue | None = integration.get(_JOB_NAME_KEY)
    return job if isinstance(job, str) and job else None
