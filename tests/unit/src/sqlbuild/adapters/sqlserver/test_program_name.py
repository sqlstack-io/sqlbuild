from __future__ import annotations

from typing import Any

import pymssql
import pytest

from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.runtime.observability.main.run_scope import run_scope


def test_given_a_run_when_sql_server_connects_then_the_program_name_names_the_run(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(pymssql, "connect", connect)
    with run_scope("run-1"):
        SqlServerAdapter().connect({"host": "db"})

    assert received["appname"] == "sqlbuild-run-1"
