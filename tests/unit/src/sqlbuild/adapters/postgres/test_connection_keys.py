"""A Postgres connection's role is set after it opens, and keys psycopg can't take are named."""

from __future__ import annotations

from typing import Any

import psycopg
import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.unit.src.sqlbuild.adapters.postgres._test_types import (
    PostgresRefusedKeyTestCase,
    PostgresRoleTestCase,
)


class _RawConnection:
    def __init__(self) -> None:
        self.statements: list[str] = []

    def cursor(self) -> _RawConnection:
        return self

    def execute(self, statement: str, *_: Any) -> None:
        self.statements.append(statement)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRoleTestCase(
            description="a role is set after connecting, quoted, and never reaches libpq",
            config={"host": "db", "role": "Transformer"},
            expected_connect_keys=("application_name", "autocommit", "connect_timeout", "host"),
            expected_statements=('SET ROLE "Transformer"',),
        ),
        PostgresRoleTestCase(
            description="without a role the login role stays",
            config={"host": "db"},
            expected_connect_keys=("application_name", "autocommit", "connect_timeout", "host"),
            expected_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_role_when_postgres_connects_then_it_switches_to_it(
    test_case: PostgresRoleTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    received: dict[str, Any] = {}
    raw: _RawConnection = _RawConnection()

    def connect(**options: Any) -> _RawConnection:
        received.update(options)
        return raw

    monkeypatch.setattr(psycopg, "connect", connect)

    PostgresAdapter().connect(dict(test_case.config))

    assert (tuple(sorted(received)), tuple(raw.statements)) == (
        test_case.expected_connect_keys,
        test_case.expected_statements,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRefusedKeyTestCase(
            description="an ssh bastion is refused by name",
            config={"host": "db", "ssh": {"host": "bastion"}},
            expected_code="A402",
        ),
        PostgresRefusedKeyTestCase(
            description="autocommit is refused by name",
            config={"host": "db", "autocommit": False},
            expected_code="A403",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_key_psycopg_cant_take_when_postgres_connects_then_it_is_refused_by_name(
    test_case: PostgresRefusedKeyTestCase,
) -> None:
    with pytest.raises(AdapterUserError) as error:
        PostgresAdapter().connect(dict(test_case.config))

    assert error.value.code == test_case.expected_code
