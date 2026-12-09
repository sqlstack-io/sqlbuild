from __future__ import annotations

from types import SimpleNamespace
from typing import Any

import pytest

from sqlbuild._native import CostContext
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from sqlbuild.observability import invocation_scope
from sqlbuild.runtime.observability.query_tags.main.invocation_tags_scope import (
    invocation_tags_scope,
)
from sqlbuild.runtime.observability.query_tags.main.user_query_tag_scope import user_query_tag_scope
from tests.unit.src.sqlbuild.adapters.databricks._test_types import DatabricksQueryTagsTestCase


class _Cursor:
    def __init__(self) -> None:
        self.calls: list[dict[str, Any]] = []
        self.rowcount: int = -1

    def execute(self, sql: str, **kwargs: Any) -> None:
        self.calls.append({"sql": sql, **kwargs})

    def close(self) -> None:
        return None


class _RawConnection:
    def __init__(self) -> None:
        self.cursors: list[_Cursor] = []

    def cursor(self) -> _Cursor:
        self.cursors.append(_Cursor())
        return self.cursors[-1]


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksQueryTagsTestCase(
            description="a statement carries the invocation, run and resource as string tags",
            execute_options={},
            expected_query_tags={
                "app": "sqlbuild",
                "sqlbuild_command": "build",
                "sqlbuild_target": "prod",
                "sqlbuild_invocation_id": "i-1",
                "sqlbuild_run_id": "run-1",
                "sqlbuild_resource_type": "model",
                "sqlbuild_resource_name": "orders",
                "sqlbuild_phase": "execute",
                "sqlbuild_attempt": "1",
            },
        ),
        DatabricksQueryTagsTestCase(
            description="a value past Databricks' 128 characters is cut to 128",
            execute_options={},
            target="t" * 200,
            expected_query_tags={
                "app": "sqlbuild",
                "sqlbuild_command": "build",
                "sqlbuild_target": "t" * 128,
                "sqlbuild_invocation_id": "i-1",
                "sqlbuild_run_id": "run-1",
                "sqlbuild_resource_type": "model",
                "sqlbuild_resource_name": "orders",
                "sqlbuild_phase": "execute",
                "sqlbuild_attempt": "1",
            },
        ),
        DatabricksQueryTagsTestCase(
            description="the user's own query_tag text travels as sqlbuild_user",
            execute_options={},
            user_query_tag="finance-nightly",
            expected_query_tags={
                "app": "sqlbuild",
                "sqlbuild_command": "build",
                "sqlbuild_target": "prod",
                "sqlbuild_invocation_id": "i-1",
                "sqlbuild_run_id": "run-1",
                "sqlbuild_resource_type": "model",
                "sqlbuild_resource_name": "orders",
                "sqlbuild_phase": "execute",
                "sqlbuild_attempt": "1",
                "sqlbuild_user": "finance-nightly",
            },
        ),
        DatabricksQueryTagsTestCase(
            description="query_tags the caller passed are kept",
            execute_options={"query_tags": {"team": "finance"}},
            expected_query_tags={"team": "finance"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_when_databricks_executes_then_the_statement_carries_query_tags(
    test_case: DatabricksQueryTagsTestCase,
) -> None:
    raw: _RawConnection = _RawConnection()
    connection: _DatabricksConnection = _DatabricksConnection(raw)

    with (
        invocation_scope("i-1"),
        invocation_tags_scope(
            args=SimpleNamespace(command="build"), target=test_case.target, external_context={}
        ),
        CostContext.scope(run_id="run-1", resource_type="model", resource_name="orders"),
        user_query_tag_scope(text=test_case.user_query_tag),
    ):
        connection.cursor().execute("SELECT 1", **test_case.execute_options)

    assert raw.cursors[0].calls[0]["query_tags"] == test_case.expected_query_tags
