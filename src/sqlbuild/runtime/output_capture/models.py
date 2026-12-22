"""Immutable output capture records and accounting."""

from __future__ import annotations

from dataclasses import dataclass, field

from dagnet.runtime.output_capture.models import CommandOutputRecord as SharedOutputRecord

from sqlbuild.runtime.output_capture.constants import SQLBUILD_COMMAND_OUTPUT_PRODUCER_VERSION


@dataclass(frozen=True)
class CommandOutputRecord(SharedOutputRecord):
    """One ANSI-free bounded text chunk; schema version 2 adds its exact bytes in ``data``."""

    producer: str = "sqlbuild"
    producer_version: str = field(default=SQLBUILD_COMMAND_OUTPUT_PRODUCER_VERSION)
