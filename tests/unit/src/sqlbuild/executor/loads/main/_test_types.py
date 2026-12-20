from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass


@dataclass(frozen=True)
class SinkDestinationSessionsTestCase:
    description: str
    # The sink connection's file, relative to the project: the build's own, another, or attached.
    sink_file: str
    # The adapter the build runs on, which reads the same attach list for DuckDB and MotherDuck.
    build_adapter: str
    # The files the build's connection attaches, relative to the project.
    build_attaches: tuple[str, ...]
    # The error the sink connection's adapter raises on connect, or None when it opens.
    connect_error: str | None
    # What runs inside the sessions' block, the sink's delivery.
    body: Callable[[], None]
    expected_sink_connects: int
    expected_sink_closes: int
    # How many cursors the sink's own connection gives the opener.
    expected_sink_cursors: int
    # What the sessions' description says, or None when the block never runs.
    expected_description: str | None
    # A fragment of the error the block ends with; empty when it ends without one.
    expected_error_fragment: str
    # The file a refusal names, relative to the project, or None when the block isn't refused.
    expected_named_file: str | None = None
