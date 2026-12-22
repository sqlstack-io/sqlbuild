"""Public Python-node authoring type declarations."""

from enum import StrEnum
from typing import NotRequired, TypedDict


class AuditSeverity(StrEnum):
    """How a failing audit or check affects its build."""

    WARN = "warn"
    ERROR = "error"


class LoaderColumnSpec(TypedDict):
    """Column declaration accepted by the public loader decorator."""

    name: str
    type: NotRequired[str]
    nullable: NotRequired[bool]
    description: NotRequired[str]
    meta: NotRequired[dict[str, object]]


class SqlResourceRefKind(StrEnum):
    """Typed reference target for SQL graph resources."""

    MODEL = "model"
    SOURCE = "source"
    SEED = "seed"
