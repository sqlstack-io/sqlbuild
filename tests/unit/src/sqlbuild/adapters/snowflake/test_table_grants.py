from __future__ import annotations

from typing import Any

import pytest
from snowflake.connector.errors import ProgrammingError

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeKeptTableGrantsMissingTestCase,
    SnowflakeKeptTableGrantsRefusalTestCase,
    SnowflakeKeptTableGrantsTestCase,
)
from tests.unit.src.sqlbuild.adapters.snowflake.helpers import show_grants_row

_SHOW_GRANTS: str = "SHOW GRANTS ON TABLE ANALYTICS.MARTS.ORDERS"
_STAGE: str = "ANALYTICS.MARTS.ORDERS__STAGING"


class _Result:
    def __init__(self, rows: list[tuple[object, ...]]) -> None:
        self._rows: list[tuple[object, ...]] = rows

    def fetchall(self) -> list[tuple[object, ...]]:
        return self._rows

    def fetchone(self) -> tuple[object, ...]:
        return self._rows[0]


class _AnsweringSnowflakeAdapter(SnowflakeAdapter):
    """Answers SHOW GRANTS and CURRENT_ROLE from fixed rows."""

    def __init__(self, *, answers: dict[str, list[tuple[object, ...]]]) -> None:
        super().__init__()
        self._answers: dict[str, list[tuple[object, ...]]] = answers

    def execute(self, *, connection: Any, sql: str, params: Any = None) -> Any:
        del connection, params
        return _Result(self._answers[sql])


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeptTableGrantsTestCase(
            description="every privilege goes back; the build's own role keeps ownership",
            show_grants_rows=(
                show_grants_row("OWNERSHIP", "ROLE", "TRANSFORMER", "true"),
                show_grants_row("SELECT", "ROLE", "ANALYST"),
                show_grants_row("INSERT", "ROLE", "LOADER", "true"),
                show_grants_row("UPDATE", "ROLE", "LOADER"),
                show_grants_row("DELETE", "ROLE", "LOADER"),
                show_grants_row("TRUNCATE", "ROLE", "LOADER"),
                show_grants_row("REFERENCES", "ROLE", "ANALYST"),
                show_grants_row("EVOLVE SCHEMA", "ROLE", "LOADER"),
            ),
            current_role="TRANSFORMER",
            expected_statements=(
                f'GRANT SELECT ON TABLE {_STAGE} TO ROLE "ANALYST"',
                f'GRANT INSERT ON TABLE {_STAGE} TO ROLE "LOADER" WITH GRANT OPTION',
                f'GRANT UPDATE ON TABLE {_STAGE} TO ROLE "LOADER"',
                f'GRANT DELETE ON TABLE {_STAGE} TO ROLE "LOADER"',
                f'GRANT TRUNCATE ON TABLE {_STAGE} TO ROLE "LOADER"',
                f'GRANT REFERENCES ON TABLE {_STAGE} TO ROLE "ANALYST"',
                f'GRANT EVOLVE SCHEMA ON TABLE {_STAGE} TO ROLE "LOADER"',
            ),
        ),
        SnowflakeKeptTableGrantsTestCase(
            description="another owner gets the table back last, keeping the copied grants",
            show_grants_rows=(
                show_grants_row("SELECT", "DATABASE_ROLE", "ANALYTICS.READER"),
                show_grants_row("OWNERSHIP", "ROLE", "platform_owner", "true"),
            ),
            current_role="TRANSFORMER",
            expected_statements=(
                f'GRANT SELECT ON TABLE {_STAGE} TO DATABASE ROLE "ANALYTICS"."READER"',
                f'GRANT OWNERSHIP ON TABLE {_STAGE} TO ROLE "platform_owner" COPY CURRENT GRANTS',
            ),
        ),
        SnowflakeKeptTableGrantsTestCase(
            description="a grant the rebuild already has from schema future grants is not repeated",
            show_grants_rows=(
                show_grants_row("OWNERSHIP", "ROLE", "TRANSFORMER", "true"),
                show_grants_row("SELECT", "ROLE", "ANALYST"),
                show_grants_row("INSERT", "ROLE", "LOADER"),
                show_grants_row("REFERENCES", "ROLE", "ANALYST", "true"),
            ),
            current_role="TRANSFORMER",
            staged_grants_rows=(
                show_grants_row("OWNERSHIP", "ROLE", "TRANSFORMER", "true"),
                show_grants_row("SELECT", "ROLE", "ANALYST"),
                show_grants_row("REFERENCES", "ROLE", "ANALYST"),
            ),
            expected_statements=(
                f'GRANT INSERT ON TABLE {_STAGE} TO ROLE "LOADER"',
                f'GRANT REFERENCES ON TABLE {_STAGE} TO ROLE "ANALYST" WITH GRANT OPTION',
            ),
        ),
        SnowflakeKeptTableGrantsTestCase(
            description="a database role owner is never taken for the build's role",
            show_grants_rows=(
                show_grants_row("OWNERSHIP", "DATABASE_ROLE", "ANALYTICS.TRANSFORMER"),
            ),
            current_role="TRANSFORMER",
            expected_statements=(
                f'GRANT OWNERSHIP ON TABLE {_STAGE} TO DATABASE ROLE "ANALYTICS"."TRANSFORMER" '
                "COPY CURRENT GRANTS",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_live_table_grants_when_keeping_them_then_rebuild_gets_each_one(
    test_case: SnowflakeKeptTableGrantsTestCase,
) -> None:
    adapter: SnowflakeAdapter = _AnsweringSnowflakeAdapter(
        answers={
            _SHOW_GRANTS: list(test_case.show_grants_rows),
            f"SHOW GRANTS ON TABLE {_STAGE}": list(test_case.staged_grants_rows),
            "SELECT CURRENT_ROLE()": [(test_case.current_role,)],
        }
    )

    statements: tuple[str, ...] = adapter.render_kept_table_grants(
        connection=None,
        grants=adapter.read_kept_table_grants(
            connection=None, database="ANALYTICS", schema="MARTS", name="ORDERS"
        ),
        destination=_STAGE,
    )

    assert statements == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeptTableGrantsRefusalTestCase(
            description="a grant to a share cannot be given back, so the build stops first",
            show_grants_rows=(show_grants_row("SELECT", "SHARE", "PARTNER_SHARE"),),
            expected_error="SELECT is granted to SHARE PARTNER_SHARE",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_grant_to_non_role_when_keeping_grants_then_it_is_refused(
    test_case: SnowflakeKeptTableGrantsRefusalTestCase,
) -> None:
    adapter: SnowflakeAdapter = _AnsweringSnowflakeAdapter(
        answers={
            _SHOW_GRANTS: list(test_case.show_grants_rows),
            "SELECT CURRENT_ROLE()": [("TRANSFORMER",)],
        }
    )

    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        _ = adapter.read_kept_table_grants(
            connection=None, database="ANALYTICS", schema="MARTS", name="ORDERS"
        )


class _MissingTableSnowflakeAdapter(SnowflakeAdapter):
    """Refuses every statement with one Snowflake error."""

    def __init__(self, *, error: ProgrammingError) -> None:
        super().__init__()
        self._error: ProgrammingError = error

    def execute(self, *, connection: Any, sql: str, params: Any = None) -> Any:
        del connection, sql, params
        raise self._error


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeptTableGrantsMissingTestCase(
            description="a view at the destination has no table grants to carry",
            error_message="Table 'ORDERS' does not exist or not authorized.",
            errno=2003,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_no_table_at_the_destination_when_keeping_grants_then_none_are_carried(
    test_case: SnowflakeKeptTableGrantsMissingTestCase,
) -> None:
    adapter: SnowflakeAdapter = _MissingTableSnowflakeAdapter(
        error=ProgrammingError(msg=test_case.error_message, errno=test_case.errno)
    )

    statements: tuple[str, ...] = adapter.render_kept_table_grants(
        connection=None,
        grants=adapter.read_kept_table_grants(
            connection=None, database="ANALYTICS", schema="MARTS", name="ORDERS"
        ),
        destination=_STAGE,
    )

    assert statements == test_case.expected_statements
