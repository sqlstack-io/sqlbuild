from __future__ import annotations

import json
from types import SimpleNamespace
from typing import Any

import pytest

from sqlbuild._native import CostContext
from sqlbuild.adapters.clickhouse.classes.clickhouse_connection import _ClickHouseConnection
from sqlbuild.observability import invocation_scope, run_scope
from sqlbuild.runtime.observability.query_tags.main.invocation_tags_scope import (
    invocation_tags_scope,
)
from sqlbuild.runtime.observability.query_tags.main.user_query_tag_scope import user_query_tag_scope
from tests.unit.src.sqlbuild.adapters.clickhouse._test_types import (
    ClickHouseCancelQuotingTestCase,
    ClickHouseInsertTagsTestCase,
    ClickHouseQueryTagTestCase,
)


class _Result:
    column_names: tuple[str, ...] = ()
    column_types: tuple[Any, ...] = ()
    result_rows: tuple[Any, ...] = ()
    summary: dict[str, Any] = {}


class _Client:
    def __init__(self) -> None:
        self.settings: list[dict[str, object]] = []

    def query(self, sql: str, *, settings: dict[str, object]) -> _Result:
        del sql
        self.settings.append(settings)
        return _Result()


_TAGS: dict[str, object] = {
    "app": "sqlbuild",
    "attempt": 1,
    "command": "build",
    "invocation_id": "i-1",
    "phase": "execute",
    "resource_name": "orders",
    "resource_type": "model",
    "run_id": "run-1",
    "target": "prod",
}


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseQueryTagTestCase(
            description="the query ID names the run and log_comment carries the tags",
            user_settings={},
            expected_query_id_prefix="sqlbuild-run_1-",
            expected_log_comment=_TAGS,
        ),
        ClickHouseQueryTagTestCase(
            description="a user's query_id stays first and the run follows it",
            user_settings={"query_id": "nightly"},
            expected_query_id_prefix="nightly-sqlbuild-run_1-",
            expected_log_comment=_TAGS,
        ),
        ClickHouseQueryTagTestCase(
            description="the user's own query_tag text is in log_comment under user",
            user_settings={},
            user_query_tag="finance-nightly",
            expected_query_id_prefix="sqlbuild-run_1-",
            expected_log_comment={**_TAGS, "user": "finance-nightly"},
        ),
        ClickHouseQueryTagTestCase(
            description="a user's log_comment is kept, not replaced",
            user_settings={"log_comment": "team finance"},
            expected_query_id_prefix="sqlbuild-run_1-",
            expected_log_comment=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_when_clickhouse_runs_a_query_then_it_is_tagged_without_overriding_the_user(
    test_case: ClickHouseQueryTagTestCase,
) -> None:
    client: _Client = _Client()
    connection: _ClickHouseConnection = _ClickHouseConnection(
        client=client, interrupt_client_factory=None, user_settings=test_case.user_settings
    )

    with (
        invocation_scope("i-1"),
        invocation_tags_scope(
            args=SimpleNamespace(command="build"), target="prod", external_context={}
        ),
        CostContext.scope(run_id="run-1", resource_type="model", resource_name="orders"),
        user_query_tag_scope(text=test_case.user_query_tag),
    ):
        connection.execute("SELECT 1")
        connection.execute("SELECT 2")

    first, second = client.settings
    assert str(first["query_id"]).startswith(test_case.expected_query_id_prefix)
    assert first["query_id"] != second["query_id"]
    assert json.loads(str(first.get("log_comment", "null"))) == test_case.expected_log_comment


class _Killer:
    def __init__(self) -> None:
        self.commands: list[str] = []

    def command(self, sql: str) -> None:
        self.commands.append(sql)

    def close(self) -> None:
        return None


class _CancellingClient:
    def __init__(self) -> None:
        self.connection: _ClickHouseConnection | None = None

    def query(self, sql: str, *, settings: dict[str, object]) -> _Result:
        del sql, settings
        assert self.connection is not None
        self.connection.cancel_active_statements()
        return _Result()


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseCancelQuotingTestCase(
            description="a quote in the user's query_id is escaped in KILL QUERY",
            user_query_id="team's",
            expected_kill_prefix="KILL QUERY WHERE query_id IN ('team\\'s-sqlbuild-run_1-",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_quoted_user_query_id_when_cancelling_then_the_kill_quotes_it(
    test_case: ClickHouseCancelQuotingTestCase,
) -> None:
    killer: _Killer = _Killer()
    client: _CancellingClient = _CancellingClient()
    connection: _ClickHouseConnection = _ClickHouseConnection(
        client=client,
        interrupt_client_factory=lambda: killer,
        user_settings={"query_id": test_case.user_query_id},
    )
    client.connection = connection

    with invocation_scope("i-1"), run_scope("run-1"):
        connection.execute("SELECT 1")

    (kill,) = killer.commands
    assert kill.startswith(test_case.expected_kill_prefix)


class _InsertingClient:
    def __init__(self) -> None:
        self.settings: list[dict[str, object]] = []

    def raw_insert(self, *, settings: dict[str, object], **options: object) -> None:
        del options
        self.settings.append(settings)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseInsertTagsTestCase(
            description="a CSV bulk insert names the run in its query ID",
            insert="csv",
            expected_query_id_prefix="sqlbuild-run_1-",
        ),
        ClickHouseInsertTagsTestCase(
            description="a Parquet bulk insert names the run in its query ID",
            insert="parquet",
            expected_query_id_prefix="sqlbuild-run_1-",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_when_clickhouse_bulk_inserts_then_the_insert_is_tagged(
    test_case: ClickHouseInsertTagsTestCase,
) -> None:
    client: _InsertingClient = _InsertingClient()
    connection: _ClickHouseConnection = _ClickHouseConnection(
        client=client, interrupt_client_factory=None, user_settings={}
    )
    inserts: dict[str, Any] = {
        "csv": lambda: connection.insert_csv(table="t", column_names=("id",), payload=b"1\n"),
        "parquet": lambda: connection.insert_parquet(table="t", payload=b""),
    }

    with invocation_scope("i-1"), run_scope("run-1"):
        inserts[test_case.insert]()

    (settings,) = client.settings
    assert str(settings["query_id"]).startswith(test_case.expected_query_id_prefix)
    assert json.loads(str(settings["log_comment"]))["run_id"] == "run-1"
