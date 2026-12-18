"""A Databricks table rebuilt from a stage gets back the live table's own grants and owner."""

from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from tests.unit.src.sqlbuild.adapters.databricks._test_types import (
    DatabricksKeptTableGrantsTestCase,
)

_LIVE: str = "`main`.`mart`.`orders`"
_STAGE: str = "`main`.`mart`.`orders__staging`"
_BUILD_USER: str = "builder@example.com"


class _Result:
    def __init__(self, rows: list[tuple[object, ...]]) -> None:
        self._rows: list[tuple[object, ...]] = rows

    def fetchall(self) -> list[tuple[object, ...]]:
        return self._rows

    def fetchone(self) -> tuple[object, ...]:
        return self._rows[0]


class _AnsweringDatabricksAdapter(DatabricksAdapter):
    """Answers each statement from fixed rows; one it has no rows for is a missing table."""

    def __init__(self, *, answers: dict[str, list[tuple[object, ...]]]) -> None:
        super().__init__()
        self._answers: dict[str, list[tuple[object, ...]]] = answers

    def execute(self, *, connection: Any, sql: str) -> Any:
        del connection
        if sql not in self._answers:
            raise RuntimeError(f"[TABLE_OR_VIEW_NOT_FOUND] {sql}")
        return _Result(self._answers[sql])


def _described(owner: str) -> list[tuple[object, ...]]:
    return [
        ("order_id", "int", None),
        ("", "", ""),
        ("# Detailed Table Information", "", ""),
        ("Catalog", "main", ""),
        ("Type", "MANAGED", ""),
        ("Owner", owner, ""),
    ]


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksKeptTableGrantsTestCase(
            description="a group owner and its direct grants go to the stage; inherited ones don't",
            owner="account users",
            grant_rows=(
                ("account users", "SELECT", "TABLE", "main.mart.orders"),
                ("analysts", "MODIFY", "TABLE", "main.mart.orders"),
                ("readers", "USE SCHEMA", "SCHEMA", "main.mart"),
            ),
            destination_owner=_BUILD_USER,
            destination_rows=(),
            expected_statements=(
                f"GRANT SELECT ON TABLE {_STAGE} TO `account users`",
                f"GRANT MODIFY ON TABLE {_STAGE} TO `analysts`",
                f"ALTER TABLE {_STAGE} OWNER TO `account users`",
            ),
        ),
        DatabricksKeptTableGrantsTestCase(
            description="a table the build owns gets its grants and no owner change",
            owner=_BUILD_USER,
            grant_rows=(("account users", "SELECT", "TABLE", "main.mart.orders"),),
            destination_owner=_BUILD_USER,
            destination_rows=(),
            expected_statements=(f"GRANT SELECT ON TABLE {_STAGE} TO `account users`",),
        ),
        DatabricksKeptTableGrantsTestCase(
            description="a destination that already has the access gets nothing",
            owner="account users",
            grant_rows=(("account users", "SELECT", "TABLE", "main.mart.orders"),),
            destination_owner="account users",
            destination_rows=(("account users", "SELECT", "TABLE", "main.mart.orders__staging"),),
            expected_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_granted_live_table_when_keeping_its_access_then_the_stage_gets_what_it_lacks(
    test_case: DatabricksKeptTableGrantsTestCase,
) -> None:
    adapter: DatabricksAdapter = _AnsweringDatabricksAdapter(
        answers={
            f"DESCRIBE TABLE EXTENDED {_LIVE}": _described(test_case.owner),
            f"SHOW GRANTS ON TABLE {_LIVE}": list(test_case.grant_rows),
            f"DESCRIBE TABLE EXTENDED {_STAGE}": _described(test_case.destination_owner),
            f"SHOW GRANTS ON TABLE {_STAGE}": list(test_case.destination_rows),
            "SELECT current_user()": [(_BUILD_USER,)],
        }
    )

    statements: tuple[str, ...] = adapter.render_kept_table_grants(
        connection=None,
        grants=adapter.read_kept_table_grants(
            connection=None, database="main", schema="mart", name="orders"
        ),
        destination=_STAGE,
    )

    assert statements == test_case.expected_statements
