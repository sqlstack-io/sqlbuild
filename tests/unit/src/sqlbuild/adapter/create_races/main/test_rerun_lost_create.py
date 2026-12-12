"""A create of a missing object that loses a race with another session runs again; others fail."""

from __future__ import annotations

from contextlib import nullcontext

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapter.create_races.main._test_types import CreateRaceTestCase
from tests.unit.src.sqlbuild.adapter.create_races.main.helpers import (
    RaceLosingConnection,
    databricks_state_table,
    orders_insert,
    sql_server_create_then_insert,
    sql_server_index,
    sql_server_schema,
)

_SQL_SERVER_SCHEMA_EXISTS: str = (
    "(2714, b\"There is already an object named 'orders_state' in the database.DB-Lib error "
    'message 20018, severity 16:\\nGeneral SQL Server error: Check messages from the SQL Server\\n")'
)
_SQL_SERVER_INDEX_EXISTS: str = (
    '(1913, b"The operation failed because an index or statistics with name '
    "'ix_node_results_run' already exists on table 'orders_state.node_results'.\")"
)
_DELTA_PROTOCOL_CHANGED: str = (
    "[DELTA_PROTOCOL_CHANGED] ProtocolChangedException: The protocol version of the Delta table "
    "has been changed by a concurrent update. This happens when multiple writers are writing to "
    "an empty directory."
)


@pytest.mark.parametrize(
    "test_case",
    [
        CreateRaceTestCase(
            description="a SQL Server schema another session created first",
            adapter=SqlServerAdapter,
            statement=sql_server_schema,
            errors=(_SQL_SERVER_SCHEMA_EXISTS,),
            expected_attempts=2,
            expected_outcome=nullcontext(),
        ),
        CreateRaceTestCase(
            description="a SQL Server state index another session created first",
            adapter=SqlServerAdapter,
            statement=sql_server_index,
            errors=(_SQL_SERVER_INDEX_EXISTS,),
            expected_attempts=2,
            expected_outcome=nullcontext(),
        ),
        CreateRaceTestCase(
            description="a Databricks state table another writer created at the same time",
            adapter=DatabricksAdapter,
            statement=databricks_state_table,
            errors=(_DELTA_PROTOCOL_CHANGED, _DELTA_PROTOCOL_CHANGED),
            expected_attempts=3,
            expected_outcome=nullcontext(),
        ),
        CreateRaceTestCase(
            description="a conflict that outlasts every attempt fails",
            adapter=SqlServerAdapter,
            statement=sql_server_schema,
            errors=(_SQL_SERVER_SCHEMA_EXISTS,) * 4,
            expected_attempts=4,
            expected_outcome=pytest.raises(RuntimeError, match="already an object named"),
        ),
        CreateRaceTestCase(
            description="a create refused for another reason fails at once",
            adapter=SqlServerAdapter,
            statement=sql_server_schema,
            errors=("(2760, b\"The specified schema name 'orders_state' either does not exist\")",),
            expected_attempts=1,
            expected_outcome=pytest.raises(RuntimeError, match="does not exist"),
        ),
        CreateRaceTestCase(
            description="a batch that also writes fails at once, so its writes don't repeat",
            adapter=SqlServerAdapter,
            statement=sql_server_create_then_insert,
            errors=(_SQL_SERVER_SCHEMA_EXISTS,),
            expected_attempts=1,
            expected_outcome=pytest.raises(RuntimeError, match="already an object named"),
        ),
        CreateRaceTestCase(
            description="a write that isn't a create fails at once on the same conflict",
            adapter=DatabricksAdapter,
            statement=orders_insert,
            errors=(_DELTA_PROTOCOL_CHANGED,),
            expected_attempts=1,
            expected_outcome=pytest.raises(RuntimeError, match="DELTA_PROTOCOL_CHANGED"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_create_that_lost_a_race_when_executed_then_only_an_idempotent_create_runs_again(
    test_case: CreateRaceTestCase,
) -> None:
    adapter: BaseAdapter = test_case.adapter()
    sql: str = test_case.statement(adapter)
    connection: RaceLosingConnection = RaceLosingConnection(test_case.errors)

    with test_case.expected_outcome:
        _ = adapter.execute(connection=connection, sql=sql)

    assert connection.executed_sql == [sql] * test_case.expected_attempts
