from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True)
class FailedResultTestCase:
    """One failed result built or copied through `failed_result`, and the fields it must carry."""

    description: str
    target: Any
    arguments: dict[str, Any]
    expected_fields: dict[str, Any]
    expected_record: dict[str, Any]


@dataclass(frozen=True)
class RefusedFailedResultTestCase:
    """A failed result `failed_result` refuses to build, and the error it raises."""

    description: str
    arguments: dict[str, Any]
    expected_error: type[Exception]
    expected_message: str


@dataclass(frozen=True)
class NodeErrorCodeTestCase:
    """An exception from a node's own work, and the failure code it is recorded with."""

    description: str
    code: object
    expected_code: str
