"""Lifecycle event factory entrypoint."""

from collections.abc import Mapping
from datetime import datetime
from types import MappingProxyType

from dagnet.runtime.observability.main.create_lifecycle_event import (
    create_lifecycle_event as _create_lifecycle_event,
)
from dagnet.runtime.observability.models import LifecycleEvent
from dagnet.runtime.observability.types import JSONValue

from sqlbuild._native import validate_lifecycle_producer
from sqlbuild.runtime.observability.constants import SQLBUILD_PRODUCER


def create_lifecycle_event(
    *,
    event_type: str,
    payload: Mapping[str, JSONValue] = MappingProxyType({}),
    event_id: str | None = None,
    occurred_at: datetime | None = None,
    producer: str = "sqlbuild",
    producer_version: str | None = None,
) -> LifecycleEvent:
    """Create a validated lifecycle fact from the active execution identity."""

    if producer_version is None:
        validate_lifecycle_producer(producer=producer, producer_version=None)
        producer_version = SQLBUILD_PRODUCER[1]
    return _create_lifecycle_event(
        event_type=event_type,
        payload=payload,
        event_id=event_id,
        occurred_at=occurred_at,
        producer=producer,
        producer_version=producer_version,
    )
