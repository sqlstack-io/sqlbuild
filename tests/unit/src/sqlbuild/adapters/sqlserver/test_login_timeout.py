"""A SQL Server connection attempt waits 30 seconds unless the project sets `login_timeout`."""

from __future__ import annotations

from typing import Any

import mssql_python
import pytest

from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters.sqlserver._test_types import SqlServerLoginTimeoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerLoginTimeoutTestCase(
            description="a connection without its own timeout waits 30 seconds",
            config={"host": "db"},
            expected_login_timeout=30,
        ),
        SqlServerLoginTimeoutTestCase(
            description="an empty login_timeout counts as unset",
            config={"host": "db", "login_timeout": ""},
            expected_login_timeout=30,
        ),
        SqlServerLoginTimeoutTestCase(
            description="a login_timeout of 0 keeps the login waiting without a limit",
            config={"host": "db", "login_timeout": 0},
            expected_login_timeout=0,
        ),
        SqlServerLoginTimeoutTestCase(
            description="the project's login_timeout wins",
            config={"host": "db", "login_timeout": 120},
            expected_login_timeout=120,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_config_when_sql_server_connects_then_the_login_has_a_timeout(
    test_case: SqlServerLoginTimeoutTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(mssql_python, "connect", connect)

    SqlServerAdapter().connect({"username": "reader", **test_case.config})

    assert received["uid"] == "reader"
    assert (
        received["attrs_before"][mssql_python.SQL_ATTR_LOGIN_TIMEOUT]
        == test_case.expected_login_timeout
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
