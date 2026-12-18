"""Invalid credentials and TLS options must fail before a login attempt."""

import sys
from typing import Any

import mssql_python
import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters.sqlserver._test_types import (
    SqlServerConnectionErrorTestCase,
    SqlServerEndpointTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerEndpointTestCase("server alias", {"server": "db", "port": 1444}, "db,1444"),
        SqlServerEndpointTestCase("embedded port", {"host": "db:1445"}, "db,1445"),
        SqlServerEndpointTestCase("named instance", {"host": r"db\warehouse"}, r"db\warehouse"),
        SqlServerEndpointTestCase("default host dials loopback", {}, "127.0.0.1,1433", "localhost"),
        SqlServerEndpointTestCase(
            "localhost dials loopback", {"host": "LocalHost"}, "127.0.0.1,1433", "localhost"
        ),
        SqlServerEndpointTestCase(
            "local alias", {"server": "(local)"}, "127.0.0.1,1433", "localhost"
        ),
        SqlServerEndpointTestCase(
            "dot alias with embedded port", {"host": ".:1446"}, "127.0.0.1,1446", "localhost"
        ),
        SqlServerEndpointTestCase(
            "local named instance",
            {"host": r"localhost\warehouse"},
            r"127.0.0.1\warehouse",
            "localhost",
        ),
        SqlServerEndpointTestCase("loopback address", {"host": "127.0.0.1"}, "127.0.0.1,1433"),
    ],
    ids=lambda case: case.description,
)
def test_given_endpoint_when_connecting_then_driver_uses_requested_server(
    test_case: SqlServerEndpointTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(mssql_python, "connect", connect)
    SqlServerAdapter().connect(
        {"user": "reader", "database": "orders", "encrypt": "off", **test_case.config}
    )
    assert received["server"] == test_case.expected_server
    assert received.get("hostnameincertificate") == test_case.expected_certificate_name
    assert received["database"] == "orders"
    assert received["encrypt"] == "no"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerConnectionErrorTestCase("missing user never selects sa", {}, "user"),
        SqlServerConnectionErrorTestCase("blank alias", {"username": " "}, "user"),
        SqlServerConnectionErrorTestCase("null user", {"user": None}, "user"),
        SqlServerConnectionErrorTestCase(
            "unknown database key", {"user": "reader", "dbname": "orders"}, "dbname.*database"
        ),
        SqlServerConnectionErrorTestCase(
            "database does not hide an unknown key",
            {"user": "reader", "database": "orders", "dbname": "archive"},
            "dbname.*database",
        ),
        SqlServerConnectionErrorTestCase(
            "null password", {"user": "reader", "password": None}, "password"
        ),
        SqlServerConnectionErrorTestCase(
            "unknown encryption mode", {"user": "reader", "encrypt": "maybe"}, "encrypt"
        ),
        SqlServerConnectionErrorTestCase(
            "invalid certificate trust",
            {"user": "reader", "trust_server_certificate": "maybe"},
            "trust_server_certificate",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_settings_when_connecting_then_the_setting_is_named(
    test_case: SqlServerConnectionErrorTestCase,
) -> None:
    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        SqlServerAdapter().connect({"host": "127.0.0.1", "port": 1, **test_case.config})


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerConnectionErrorTestCase(
            "missing driver",
            {"user": "reader"},
            r"sqlbuild\[sqlserver\].*macOS 15.*glibc 2\.28.*Windows x64",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_missing_driver_when_connecting_then_platform_requirements_are_named(
    test_case: SqlServerConnectionErrorTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setitem(sys.modules, "mssql_python", None)
    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        SqlServerAdapter().connect(test_case.config)
