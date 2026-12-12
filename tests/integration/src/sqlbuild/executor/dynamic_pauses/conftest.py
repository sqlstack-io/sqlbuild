"""A file-backed DuckDB with a staging schema, so a heartbeat can open its own connection."""

from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from sqlbuild.executor.dynamic_pauses.classes.dynamic_heartbeat import DynamicHeartbeat
from tests.integration.src.sqlbuild.executor.dynamic_pauses.helpers import (
    PausingDuckDbAdapter,
)


@pytest.fixture(autouse=True)
def heartbeats_stop_with_the_test(monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
    """Stop the heartbeats of holds a test never releases, as the holding build's exit would."""

    started: list[DynamicHeartbeat] = []
    start: Any = DynamicHeartbeat.start

    def recorded_start(self: DynamicHeartbeat) -> None:
        started.append(self)
        start(self)

    monkeypatch.setattr(DynamicHeartbeat, "start", recorded_start)
    yield
    for heartbeat in started:
        heartbeat.stop()


@pytest.fixture
def database_path(tmp_path: Path) -> Path:
    return tmp_path / "lease.duckdb"


@pytest.fixture
def adapter() -> PausingDuckDbAdapter:
    return PausingDuckDbAdapter()


@pytest.fixture
def connection(adapter: PausingDuckDbAdapter, database_path: Path) -> Iterator[Any]:
    opened: Any = adapter.connect({"database": str(database_path)})
    opened.execute("CREATE SCHEMA staging")
    yield opened
    adapter.close(opened)
