"""A PostgreSQL connection attempt waits 30 seconds unless the project or libpq sets its own."""

from __future__ import annotations

import os
from typing import Any

import psycopg
import pytest

from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.unit.src.sqlbuild.adapters.postgres._test_types import PostgresConnectTimeoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresConnectTimeoutTestCase(
            description="a connection without its own timeout waits 30 seconds",
            config={"host": "db"},
            environment=(),
            expected_connect_timeout=30,
        ),
        PostgresConnectTimeoutTestCase(
            description="the project's connect_timeout wins",
            config={"host": "db", "connect_timeout": 5},
            environment=(),
            expected_connect_timeout=5,
        ),
        PostgresConnectTimeoutTestCase(
            description="the project's connect_timeout of 0 keeps waiting without a limit",
            config={"host": "db", "connect_timeout": 0},
            environment=(),
            expected_connect_timeout=0,
        ),
        PostgresConnectTimeoutTestCase(
            description="a connect_timeout of 0 in conninfo is left to libpq",
            config={"host": "db", "conninfo": "dbname=shop connect_timeout=0"},
            environment=(),
            expected_connect_timeout=None,
        ),
        PostgresConnectTimeoutTestCase(
            description="a PGCONNECT_TIMEOUT of 0 is left to libpq",
            config={"host": "db"},
            environment=(("PGCONNECT_TIMEOUT", "0"),),
            expected_connect_timeout=None,
        ),
        PostgresConnectTimeoutTestCase(
            description="a connect_timeout in conninfo is left to libpq",
            config={"host": "db", "conninfo": "dbname=shop connect_timeout=90"},
            environment=(),
            expected_connect_timeout=None,
        ),
        PostgresConnectTimeoutTestCase(
            description="an empty PGCONNECT_TIMEOUT counts as unset",
            config={"host": "db"},
            environment=(("PGCONNECT_TIMEOUT", ""),),
            expected_connect_timeout=30,
        ),
        PostgresConnectTimeoutTestCase(
            description="a connection through a service file is left to libpq",
            config={"service": "shop"},
            environment=(),
            expected_connect_timeout=None,
        ),
        PostgresConnectTimeoutTestCase(
            description="PGSERVICE in the environment is left to libpq",
            config={"host": "db"},
            environment=(("PGSERVICE", "shop"),),
            expected_connect_timeout=None,
        ),
        PostgresConnectTimeoutTestCase(
            description="PGCONNECT_TIMEOUT in the environment is left to libpq",
            config={"host": "db"},
            environment=(("PGCONNECT_TIMEOUT", "90"),),
            expected_connect_timeout=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_config_when_postgres_connects_then_the_attempt_has_a_timeout(
    test_case: PostgresConnectTimeoutTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(psycopg, "connect", connect)
    monkeypatch.setattr(os, "environ", dict(test_case.environment))

    PostgresAdapter().connect(dict(test_case.config))

    assert received.get("connect_timeout") == test_case.expected_connect_timeout


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
