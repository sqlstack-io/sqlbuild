"""SQL Server batch errors and session lifetime."""

import mssql_python
import pytest

from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_connection import _SqlServerConnection
from tests.integration.src.sqlbuild.adapters.sqlserver._test_types import SqlServerSessionTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerSessionTestCase(
            description="a batch reports a later error and disconnects on close",
            sql="INSERT #orders VALUES (1); THROW 51000, 'order rejected', 1;",
            expected_error="order rejected",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbuild_session_when_batch_fails_then_error_surfaces_and_close_logs_out(
    test_case: SqlServerSessionTestCase,
    adapter: SqlServerAdapter,
    connection: _SqlServerConnection,
    sqlserver_container_config: dict[str, object],
) -> None:
    session: _SqlServerConnection = adapter.connect(sqlserver_container_config)
    try:
        session_id: int = session.execute("SELECT @@SPID").fetchone()[0]
        session.execute("CREATE TABLE #orders (id int)")
        with pytest.raises(mssql_python.ProgrammingError, match=test_case.expected_error):
            adapter.execute(connection=session, sql=test_case.sql)
    finally:
        session.close()
    # The server processes the disconnect asynchronously.
    assert (
        connection.execute(
            "SET NOCOUNT ON; DECLARE @deadline datetime2 = DATEADD(second, 2, SYSDATETIME()); "
            f"WHILE EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE session_id = {session_id}) "
            "AND SYSDATETIME() < @deadline WAITFOR DELAY '00:00:00.050'; "
            f"SELECT session_id FROM sys.dm_exec_sessions WHERE session_id = {session_id}"
        ).fetchone()
        is None
    )
