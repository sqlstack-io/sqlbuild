"""A create of a missing object that overlaps another session's create of it runs again."""

from __future__ import annotations

import json
from contextlib import nullcontext
from pathlib import Path
from threading import Timer
from typing import Any

import duckdb
import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.adapters.duckdb._test_types import CreateRaceTestCase

_INPUTS: dict[str, Any] = json.loads(
    Path("benchmarks/duckshop/edge_cases/orchestration/state_object_create_race.json").read_text()
)


@pytest.mark.parametrize(
    "test_case",
    [
        CreateRaceTestCase(
            description="a schema created if missing waits out the other session's create",
            create=_INPUTS["creates"][0],
            expected_outcome=nullcontext(),
        ),
        CreateRaceTestCase(
            description="a table created if missing waits out the other session's create",
            create=_INPUTS["creates"][1],
            expected_outcome=nullcontext(),
        ),
        CreateRaceTestCase(
            description="a create without IF NOT EXISTS still fails on the conflict",
            create=_INPUTS["unguarded_create"],
            expected_outcome=pytest.raises(duckdb.TransactionException, match="write-write"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_another_session_creating_the_same_object_when_a_create_overlaps_then_only_idempotent_creates_run_again(
    test_case: CreateRaceTestCase, adapter: DuckDbAdapter, connection: Any
) -> None:
    create: str = test_case.create
    other_session: Any = connection.cursor()
    _ = other_session.execute("BEGIN")
    _ = other_session.execute(create)
    commit: Timer = Timer(
        _INPUTS["other_commit_after_seconds"], other_session.execute, args=("COMMIT",)
    )
    commit.start()
    try:
        with test_case.expected_outcome:
            _ = adapter.execute(connection=connection, sql=create)
    finally:
        commit.join()
    other_session.close()
