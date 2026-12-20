from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import cast

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.loads.main import _sink_destination_sessions
from sqlbuild.executor.loads.main._sink_destination_sessions import sink_destination_sessions
from tests.unit.src.sqlbuild.executor.loads.main._test_types import (
    SinkDestinationSessionsTestCase,
)
from tests.unit.src.sqlbuild.executor.loads.main.helpers import deliver, fail_delivery

_BUILD_FILE: str = "shop.duckdb"
_TOKEN: str = "secret-token-123"
# A token only the error's URL carries, which only the URL parameter pattern can hide.
_URL_TOKEN: str = "url-token-456"
_NAMED: str = "connection 'serving'"


class _RecordingConnection:
    def __init__(self) -> None:
        self.cursors: int = 0

    def cursor(self) -> object:
        self.cursors += 1
        return object()


class _RecordingAdapter:
    adapter_name: str = "duckdb"

    def __init__(self, *, connect_error: str | None = None) -> None:
        self.connect_error: str | None = connect_error
        self.connected: list[_RecordingConnection] = []
        self.closed: list[object] = []

    def connect(self, config: dict[str, object]) -> _RecordingConnection:
        del config
        if self.connect_error is not None:
            raise ValueError(self.connect_error)
        connection: _RecordingConnection = _RecordingConnection()
        self.connected.append(connection)
        return connection

    def close(self, connection: object) -> None:
        self.closed.append(connection)


@pytest.mark.parametrize(
    "test_case",
    [
        SinkDestinationSessionsTestCase(
            description="the build's own file is refused, so a sink can't replace its tables",
            sink_file=_BUILD_FILE,
            build_adapter="duckdb",
            build_attaches=(),
            connect_error=None,
            body=deliver,
            expected_sink_connects=0,
            expected_sink_closes=0,
            expected_sink_cursors=0,
            expected_description=None,
            expected_error_fragment=(
                "the DuckDB file the build writes, where a sink could replace the build's own tables"
            ),
            expected_named_file=_BUILD_FILE,
        ),
        SinkDestinationSessionsTestCase(
            description="another file gets its own connection, closed after delivery",
            sink_file="archive.duckdb",
            build_adapter="duckdb",
            build_attaches=(),
            connect_error=None,
            body=deliver,
            expected_sink_connects=1,
            expected_sink_closes=1,
            expected_sink_cursors=1,
            expected_description=_NAMED,
            expected_error_fragment="",
        ),
        SinkDestinationSessionsTestCase(
            description="another file's connection is closed when the delivery raises",
            sink_file="archive.duckdb",
            build_adapter="duckdb",
            build_attaches=(),
            connect_error=None,
            body=fail_delivery,
            expected_sink_connects=1,
            expected_sink_closes=1,
            expected_sink_cursors=1,
            expected_description=_NAMED,
            expected_error_fragment="delivery failed",
        ),
        SinkDestinationSessionsTestCase(
            description="a connection that can't open fails as the sink's error, its token hidden",
            sink_file="archive.duckdb",
            build_adapter="duckdb",
            build_attaches=(),
            connect_error=f"IO Error: md:serving?motherduck_token={_URL_TOKEN} refused ({_TOKEN})",
            body=deliver,
            expected_sink_connects=0,
            expected_sink_closes=0,
            expected_sink_cursors=0,
            expected_description=None,
            expected_error_fragment="connection 'serving' could not be opened: IO Error",
        ),
        SinkDestinationSessionsTestCase(
            description="a file the build attaches is refused, naming the connection",
            sink_file="archive.duckdb",
            build_adapter="duckdb",
            build_attaches=("archive.duckdb",),
            connect_error=None,
            body=deliver,
            expected_sink_connects=0,
            expected_sink_closes=0,
            expected_sink_cursors=0,
            expected_description=None,
            expected_error_fragment="a DuckDB file the build's connection already attaches",
            expected_named_file="archive.duckdb",
        ),
        SinkDestinationSessionsTestCase(
            description="a file a MotherDuck build attaches is refused too",
            sink_file="archive.duckdb",
            build_adapter="motherduck",
            build_attaches=("archive.duckdb",),
            connect_error=None,
            body=deliver,
            expected_sink_connects=0,
            expected_sink_closes=0,
            expected_sink_cursors=0,
            expected_description=None,
            expected_error_fragment="a DuckDB file the build's connection already attaches",
            expected_named_file="archive.duckdb",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_duckdb_sink_destination_when_opening_its_session_then_the_right_connection_writes(
    test_case: SinkDestinationSessionsTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    build_adapter: _RecordingAdapter = _RecordingAdapter()
    build_adapter.adapter_name = test_case.build_adapter
    sink_adapter: _RecordingAdapter = _RecordingAdapter(connect_error=test_case.connect_error)
    resolved: list[str] = []

    def resolve(*, adapter_name: str) -> _RecordingAdapter:
        resolved.append(adapter_name)
        return sink_adapter

    monkeypatch.setattr(_sink_destination_sessions, "resolve_adapter", resolve)
    build_config: dict[str, object] = {
        "database": str(tmp_path / _BUILD_FILE),
        "attach": [{"path": str(tmp_path / file)} for file in test_case.build_attaches],
    }
    destination: tuple[str, str, dict[str, object]] = (
        "serving",
        "duckdb",
        {"database": str(tmp_path / "." / test_case.sink_file), "token": _TOKEN},
    )

    error: Exception | None = None
    description: object = None
    try:
        with sink_destination_sessions(
            destination=destination,
            warehouse=(cast(BaseAdapter, build_adapter), build_config),
        ) as sessions:
            description = sessions["serving"]["description"]
            opener: Callable[[], object] = cast(Callable[[], object], sessions["serving"]["opener"])
            opener()
            test_case.body()
    except RuntimeError as raised:
        error = raised

    sink_connections: list[_RecordingConnection] = sink_adapter.connected
    assert len(sink_connections) == test_case.expected_sink_connects
    assert len(sink_adapter.closed) == test_case.expected_sink_closes
    assert sink_adapter.closed == sink_connections[: test_case.expected_sink_closes]
    assert build_adapter.connected == [] and build_adapter.closed == []
    assert sum(c.cursors for c in sink_connections) == test_case.expected_sink_cursors
    assert (resolved == []) == (
        test_case.sink_file == _BUILD_FILE or bool(test_case.build_attaches)
    )
    assert description == test_case.expected_description
    assert (error is None) == (test_case.expected_error_fragment == ""), error
    assert test_case.expected_error_fragment in str(error or ""), error
    assert _TOKEN not in str(error) and _URL_TOKEN not in str(error)
    if test_case.expected_named_file is not None:
        named: str = str(tmp_path / "." / test_case.expected_named_file)
        assert f"connection 'serving' names {named}, " in str(error), error
