from __future__ import annotations

from collections.abc import Iterator

import clickhouse_connect.driver
import pytest
from clickhouse_connect.driver.exceptions import OperationalError, ProgrammingError

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from tests.unit.src.sqlbuild.adapters.clickhouse._test_types import (
    ClickHouseConnectErrorTestCase,
    ConnectionAddressTestCase,
    SessionSettingConflictTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SessionSettingConflictTestCase(
            description="join_use_nulls turned off",
            settings={"join_use_nulls": 0, "max_threads": 4},
            expected_code="A710",
            expected_message=(
                "ClickHouse connection settings override settings SQLBuild requires: join_use_nulls"
            ),
        ),
        SessionSettingConflictTestCase(
            description="two conflicting settings",
            settings={"union_default_mode": "ALL", "mutations_sync": False},
            expected_code="A710",
            expected_message=(
                "ClickHouse connection settings override settings SQLBuild requires: "
                "mutations_sync, union_default_mode"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_conflicting_user_settings_when_connecting_then_coded_error_names_them(
    test_case: SessionSettingConflictTestCase,
) -> None:
    with pytest.raises(AdapterUserError) as error:
        ClickHouseAdapter().connect(
            {"host": "127.0.0.1", "port": 1, "connect_timeout": 1, "settings": test_case.settings}
        )

    assert (error.value.code, error.value.message) == (
        test_case.expected_code,
        test_case.expected_message,
    )


class _ClientOpened(Exception):
    """Raised in place of opening a client, holding where it would connect."""


@pytest.mark.parametrize(
    "test_case",
    [
        ConnectionAddressTestCase(
            description="a dsn alone gives the host, port, user and database",
            config={"dsn": "clickhouse://loader:secret@ch.example.com:8443/analytics"},
            expected_address=("https", "ch.example.com", 8443, "loader", "analytics", 15),
        ),
        ConnectionAddressTestCase(
            description="keys the connection sets win over the dsn",
            config={
                "dsn": "clickhouse://loader:secret@ch.example.com:8443/analytics",
                "host": "replica.example.com",
                "user": "reader",
                "password": "r",
                "connect_timeout": 3,
            },
            expected_address=("https", "replica.example.com", 8443, "reader", "analytics", 3),
        ),
        ConnectionAddressTestCase(
            description="without a dsn, the defaults stay, and the user's own database is used",
            config={},
            expected_address=("http", "localhost", 8123, "default", None, 15),
        ),
        ConnectionAddressTestCase(
            description="repeating the dsn's own user keeps its password",
            config={"user": "loader", "dsn": "clickhouse://loader:secret@ch.example.com"},
            expected_address=("http", "ch.example.com", 8123, "loader", None, 15),
        ),
        ConnectionAddressTestCase(
            description="username names the user too",
            config={"host": "ch", "username": "reader", "secure": True},
            expected_address=("https", "ch", 8443, "reader", None, 15),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_when_connecting_then_it_reaches_the_server_its_keys_and_dsn_name(
    test_case: ConnectionAddressTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    def opened(
        interface: str,
        host: str,
        port: int,
        username: str,
        password: str,
        database: str | None,
        *_: object,
        **options: object,
    ) -> None:
        raise _ClientOpened((interface, host, port, username, database, options["connect_timeout"]))

    monkeypatch.setattr(clickhouse_connect.driver, "HttpClient", opened)

    with pytest.raises(_ClientOpened) as error:
        ClickHouseAdapter().connect(dict(test_case.config))

    assert error.value.args[0] == test_case.expected_address


@pytest.mark.parametrize(
    "test_case",
    [
        SessionSettingConflictTestCase(
            description="user and username both set",
            settings={},
            expected_code="A721",
            expected_message="ClickHouse connection sets both user and username",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_user_and_username_when_connecting_then_it_is_refused(
    test_case: SessionSettingConflictTestCase,
) -> None:
    with pytest.raises(AdapterUserError) as error:
        ClickHouseAdapter().connect({"user": "a", "username": "b", "settings": test_case.settings})

    assert (error.value.code, error.value.message) == (
        test_case.expected_code,
        test_case.expected_message,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SessionSettingConflictTestCase(
            description="another user and no password",
            settings={"user": "reader"},
            expected_code="A721",
            expected_message="ClickHouse dsn holds a password for its own user",
        ),
        SessionSettingConflictTestCase(
            description="another user and an empty password, as an unset variable gives",
            settings={"user": "reader", "password": ""},
            expected_code="A721",
            expected_message="ClickHouse dsn holds a password for its own user",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_dsn_password_and_another_user_when_connecting_then_it_is_refused(
    test_case: SessionSettingConflictTestCase,
) -> None:
    with pytest.raises(AdapterUserError) as error:
        ClickHouseAdapter().connect(
            {**test_case.settings, "dsn": "clickhouse://loader:secret@ch.example.com"}
        )

    assert (error.value.code, error.value.message[:48]) == (
        test_case.expected_code,
        test_case.expected_message,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseConnectErrorTestCase(
            description="an unrelated settings error, then a failed reconnect",
            errors=(
                ProgrammingError("Setting async_insert is unknown to this client"),
                OperationalError("connection reset"),
            ),
            expected_error_match="async_insert is unknown",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_settings_error_and_a_failed_reconnect_when_connecting_then_the_first_error_stands(
    test_case: ClickHouseConnectErrorTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    errors: Iterator[Exception] = iter(test_case.errors)
    attempts: list[object] = []

    def opened(*_: object, **options: object) -> None:
        attempts.append(options.get("settings"))
        raise next(errors)

    monkeypatch.setattr(clickhouse_connect.driver, "HttpClient", opened)

    with pytest.raises(ProgrammingError, match=test_case.expected_error_match):
        ClickHouseAdapter().connect({"host": "127.0.0.1", "settings": {"max_threads": 4}})

    assert attempts[1:] == [{}]
