from __future__ import annotations

import os
from typing import Any

import psycopg
import pytest

from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.runtime.observability.main.run_scope import run_scope
from tests.unit.src.sqlbuild.adapters.postgres._test_types import (
    PostgresApplicationNameTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresApplicationNameTestCase(
            description="a connection is named after its run",
            config={"host": "db"},
            expected_application_name="sqlbuild-run-1",
        ),
        PostgresApplicationNameTestCase(
            description="an application_name the user set stays first",
            config={"host": "db", "application_name": "finance"},
            expected_application_name="finance sqlbuild-run-1",
        ),
        PostgresApplicationNameTestCase(
            description="a long user name is shortened so the run still fits in 63 bytes",
            config={"host": "db", "application_name": "x" * 80},
            expected_application_name="x" * 48 + " sqlbuild-run-1",
        ),
        PostgresApplicationNameTestCase(
            description="a non-ASCII user name is cut by the bytes Postgres stores once escaped",
            config={"host": "db", "application_name": "é" * 40},
            expected_application_name="é" * 6 + " sqlbuild-run-1",
        ),
        PostgresApplicationNameTestCase(
            description="an application_name in conninfo stays first",
            config={"host": "db", "conninfo": "dbname=shop application_name=finance"},
            expected_application_name="finance sqlbuild-run-1",
        ),
        PostgresApplicationNameTestCase(
            description="PGAPPNAME from the environment stays first",
            config={"host": "db"},
            environment=(("PGAPPNAME", "finance"),),
            expected_application_name="finance sqlbuild-run-1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_when_postgres_connects_then_application_name_names_the_run(
    test_case: PostgresApplicationNameTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: dict[str, Any] = {}

    def connect(**options: Any) -> object:
        received.update(options)
        return object()

    monkeypatch.setattr(psycopg, "connect", connect)
    monkeypatch.setattr(os, "environ", dict(test_case.environment))
    with run_scope("run-1"):
        PostgresAdapter().connect(dict(test_case.config))

    assert received["application_name"] == test_case.expected_application_name
    assert received["host"] == "db"
