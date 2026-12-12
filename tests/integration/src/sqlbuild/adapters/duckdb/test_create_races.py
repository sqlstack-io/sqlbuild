"""A create of a missing object that overlaps another session's create of it runs again."""

from __future__ import annotations

import json
from contextlib import nullcontext
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import duckdb
import pytest

import sqlbuild.adapter.create_races.main.rerun_lost_create as rerun_module
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.adapters.duckdb._test_types import (
    CreateRaceTestCase,
    HookBatchRaceTestCase,
    TransactionRaceTestCase,
)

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
            expected_pauses=[0.1],
        ),
        CreateRaceTestCase(
            description="a table created if missing waits out the other session's create",
            create=_INPUTS["creates"][1],
            expected_outcome=nullcontext(),
            expected_pauses=[0.1],
        ),
        CreateRaceTestCase(
            description="a create without IF NOT EXISTS still fails on the conflict",
            create=_INPUTS["unguarded_create"],
            expected_outcome=pytest.raises(duckdb.TransactionException, match="write-write"),
            expected_pauses=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_another_session_creating_the_same_object_when_a_create_overlaps_then_only_idempotent_creates_run_again(
    test_case: CreateRaceTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    other_session: Any = connection.cursor()
    _ = other_session.execute("BEGIN")
    _ = other_session.execute(test_case.create)
    pauses: list[float] = []

    def commit_the_other_session(seconds: float) -> None:
        pauses.append(seconds)
        _ = other_session.execute("COMMIT")

    monkeypatch.setattr(rerun_module, "time", SimpleNamespace(sleep=commit_the_other_session))

    with test_case.expected_outcome:
        _ = adapter.execute(connection=connection, sql=test_case.create)

    other_session.close()
    assert pauses == test_case.expected_pauses


@pytest.mark.parametrize(
    "test_case",
    [
        HookBatchRaceTestCase(
            description="a hook batch that loses its last create fails without repeating its insert",
            expected_audit_rows=[(1,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_hook_batch_whose_last_create_overlaps_another_session_when_executed_then_its_earlier_statements_run_once(
    test_case: HookBatchRaceTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    other_session: Any = connection.cursor()
    _ = other_session.execute("BEGIN")
    _ = other_session.execute(_INPUTS["creates"][1])
    monkeypatch.setattr(rerun_module, "time", SimpleNamespace(sleep=pytest.fail))

    with pytest.raises(duckdb.TransactionException, match="write-write"):
        _ = adapter.execute(connection=connection, sql=_INPUTS["hook_batch"])

    other_session.close()
    assert connection.execute(_INPUTS["audit_rows"]).fetchall() == test_case.expected_audit_rows


@pytest.mark.parametrize(
    "test_case",
    [
        TransactionRaceTestCase(
            description="an aborted transaction's error keeps the lost race as its cause",
            expected_cause="write-write conflict",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_create_in_an_explicit_transaction_when_it_loses_the_race_then_the_conflict_stays_the_cause(
    test_case: TransactionRaceTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    other_session: Any = connection.cursor()
    _ = other_session.execute("BEGIN")
    _ = other_session.execute(_INPUTS["creates"][1])
    monkeypatch.setattr(rerun_module, "time", SimpleNamespace(sleep=lambda _seconds: None))
    _ = connection.execute("BEGIN")

    with pytest.raises(duckdb.TransactionException, match="aborted") as raised:
        _ = adapter.execute(connection=connection, sql=_INPUTS["creates"][1])

    other_session.close()
    assert test_case.expected_cause in str(raised.value.__cause__)
