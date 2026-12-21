from __future__ import annotations

from typing import Any

import mssql_python
import pytest

from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.runtime.observability.main.run_scope import run_scope
from tests.unit.src.sqlbuild.adapters.sqlserver._test_types import SqlServerProgramNameTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerProgramNameTestCase(
            description="a connection is named after its run",
            run_id="run-1",
            expected_program_name="sqlbuild-run-1",
        ),
        SqlServerProgramNameTestCase(
            description="a run ID past 128 characters is cut to SQL Server's program name limit",
            run_id="r" * 200,
            expected_program_name="sqlbuild-" + "r" * 106,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_when_sql_server_connects_then_the_program_name_names_the_run(
    test_case: SqlServerProgramNameTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(mssql_python, "connect", connect)
    with run_scope(test_case.run_id):
        SqlServerAdapter().connect({"host": "db", "user": "reader"})

    assert received["app"] == test_case.expected_program_name
