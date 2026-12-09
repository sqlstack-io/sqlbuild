"""Each built-in adapter cancelling a run's warehouse statements and confirming they stopped."""

from __future__ import annotations

import time
from pathlib import Path

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.lost_run_statements import LostRunStatements
from sqlbuild.adapter.contract.exceptions import (
    RunStatementsUnconfirmedError,
    SqlStatementExecutionError,
)
from sqlbuild.adapter.contract.models import QueryResult, RunStatementsCancellation
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.motherduck.classes.motherduck_adapter import MotherDuckAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.sqlite.classes.sqlite_adapter import SqliteAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters._test_types import (
    BigQueryRunJobsTestCase,
    DatabricksHttpPathTestCase,
    DatabricksRunQueriesTestCase,
    LostRunCancelErrorTestCase,
    LostRunUserTestCase,
    RunStatementsCancellationTestCase,
    SqlServerKillErrorTestCase,
    WarehouseQueryErrorTestCase,
)
from tests.unit.src.sqlbuild.adapters.helpers import (
    ListedJob,
    RunJobsClient,
    ScriptedRestApi,
    ScriptedWarehouse,
)

_ACTIVE: tuple[object, ...] = (101, "active")

_RUN_ID: str = "run-7"


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancellationTestCase(
            description="duckdb runs in process, so nothing can outlive the run",
            adapter=DuckDbAdapter(),
            principal=None,
            answers=(("duckdb_databases()", (((0,),),)),),
            expected=RunStatementsCancellation(confirmed=True),
        ),
        RunStatementsCancellationTestCase(
            description="duckdb fails closed when an attached database runs statements elsewhere",
            adapter=DuckDbAdapter(),
            principal=None,
            answers=(("duckdb_databases()", (((2,),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's DuckDB statements stopped: 2 attached databases "
                    "run statements outside this process, which can't be found by run"
                ),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="sqlite runs in process, so nothing can outlive the run",
            adapter=SqliteAdapter(),
            principal=None,
            answers=(),
            expected=RunStatementsCancellation(confirmed=True),
        ),
        RunStatementsCancellationTestCase(
            description="motherduck can't find a run's statements, so it fails closed",
            adapter=MotherDuckAdapter(),
            principal=None,
            answers=(),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's MotherDuck statements stopped: MotherDuck "
                    "statements don't name the run that started them"
                ),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="postgres cancels the run's active backend and leaves its idle one",
            adapter=PostgresAdapter(),
            principal="etl",
            answers=(("pg_stat_activity", ((_ACTIVE, (102, "idle")), ((102, "idle"),))),),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_sent=(
                ("application_name = 'sqlbuild-run-7'", 2),
                ("pg_cancel_backend(101)", 1),
                ("pg_cancel_backend(102)", 0),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="a statement still listed after its cancel is asked again",
            adapter=PostgresAdapter(),
            principal="etl",
            answers=(("pg_stat_activity", ((_ACTIVE,), (_ACTIVE,), ())),),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_sent=(("pg_cancel_backend(101)", 2),),
        ),
        RunStatementsCancellationTestCase(
            description="a statement the run submits while the check waits is cancelled too",
            adapter=PostgresAdapter(),
            principal="etl",
            answers=(("pg_stat_activity", ((_ACTIVE,), ((103, "active"),), ())),),
            expected=RunStatementsCancellation(confirmed=True, cancelled=2),
            expected_sent=(("pg_cancel_backend(101)", 1), ("pg_cancel_backend(103)", 1)),
        ),
        RunStatementsCancellationTestCase(
            description="a statement still running a minute after its cancel fails closed",
            adapter=PostgresAdapter(),
            principal="etl",
            answers=(("pg_stat_activity", ((_ACTIVE,),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                cancelled=1,
                reason=(
                    "can't confirm run run-7's Postgres statements stopped: 1 still running "
                    "60 s after they were cancelled"
                ),
            ),
            expected_sent=(("pg_cancel_backend(101)", 30),),
        ),
        RunStatementsCancellationTestCase(
            description="postgres fails closed on a session whose state this role can't read",
            adapter=PostgresAdapter(),
            principal="etl",
            answers=(("pg_stat_activity", (((101, None),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's Postgres statements stopped: this worker can't "
                    "see what 1 of its sessions are running; grant pg_read_all_stats and "
                    "pg_signal_backend to this worker's role, or run with the same credentials"
                ),
            ),
            expected_sent=(("pg_cancel_backend", 0),),
        ),
        RunStatementsCancellationTestCase(
            description="a run ID that can't be written into SQL as it is never reaches the warehouse",
            adapter=PostgresAdapter(),
            principal="etl",
            run_id="run'; DROP TABLE orders; --",
            answers=(),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm Postgres statements stopped: "
                    "\"run'; DROP TABLE orders; --\" isn't a run ID"
                ),
            ),
            expected_sent=(("pg_stat_activity", 0),),
        ),
        RunStatementsCancellationTestCase(
            description="sql server ends the run's sessions once it can see every session",
            adapter=SqlServerAdapter(),
            principal="etl",
            answers=(
                ("HAS_PERMS_BY_NAME", (((1,),),)),
                ("dm_exec_sessions", (((55,),), ())),
            ),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_sent=(("program_name = N'sqlbuild-run-7'", 2), ("KILL 55", 1)),
        ),
        RunStatementsCancellationTestCase(
            description="sql server without VIEW SERVER STATE fails closed instead of seeing none",
            adapter=SqlServerAdapter(),
            principal="etl",
            answers=(("HAS_PERMS_BY_NAME", (((0,),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's SQL Server sessions stopped: without VIEW SERVER "
                    "STATE this worker sees only its own sessions; grant it, with ALTER ANY "
                    "CONNECTION to end them, to this worker's login"
                ),
            ),
            expected_sent=(("dm_exec_sessions", 0),),
        ),
        RunStatementsCancellationTestCase(
            description="clickhouse kills the run's queries on every host of its cluster",
            adapter=ClickHouseAdapter(),
            principal="etl",
            answers=(
                ("currentUser()", ((("etl",),),)),
                ("system.clusters", ((("shop_cluster",),),)),
                ("system.processes", ((("sqlbuild-run_7-ab12",),), ())),
            ),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_sent=(
                ("clusterAllReplicas('shop_cluster', system.processes)", 2),
                ("position(query_id, 'sqlbuild-run_7-')", 2),
                ("KILL QUERY ON CLUSTER 'shop_cluster' WHERE query_id = 'sqlbuild-run_7-ab12'", 1),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="clickhouse fails closed on queries another user ran",
            adapter=ClickHouseAdapter(),
            principal="loader",
            answers=(("currentUser()", ((("etl",),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's ClickHouse queries stopped: they ran as loader, "
                    "this worker is etl. Run with the same credentials."
                ),
            ),
            expected_sent=(("system.processes", 0),),
        ),
        RunStatementsCancellationTestCase(
            description="snowflake cancels the statements whose query tag names the run",
            adapter=SnowflakeAdapter(),
            principal="ETL",
            answers=(
                ("QUERY_HISTORY", ((("01b-q1",),), ())),
                ("CURRENT_USER()", ((("ETL",),),)),
            ),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_sent=(
                ("QUERY_HISTORY_BY_USER(USER_NAME => CURRENT_USER(), RESULT_LIMIT => 1000)", 2),
                ('CONTAINS(QUERY_TAG, \'"run_id":"run-7"\')', 2),
                ("SYSTEM$CANCEL_QUERY('01b-q1')", 1),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="snowflake fails closed on untagged statements even with none listed",
            adapter=SnowflakeAdapter(),
            principal="ETL",
            untagged_statements=3,
            answers=(("QUERY_HISTORY", ((),)), ("CURRENT_USER()", ((("ETL",),),))),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's Snowflake statements stopped: the run sent 3 "
                    "without its tag after the warehouse rejected the tag, and untagged "
                    "statements can't be found to cancel"
                ),
            ),
        ),
        RunStatementsCancellationTestCase(
            description="snowflake still cancels the run's tagged statements when some were untagged",
            adapter=SnowflakeAdapter(),
            principal="ETL",
            untagged_statements=1,
            answers=(
                ("QUERY_HISTORY", ((("01b-q1",),), ())),
                ("CURRENT_USER()", ((("ETL",),),)),
            ),
            expected=RunStatementsCancellation(
                confirmed=False,
                cancelled=1,
                reason=(
                    "can't confirm run run-7's Snowflake statements stopped: the run sent 1 "
                    "without its tag after the warehouse rejected the tag, and untagged "
                    "statements can't be found to cancel"
                ),
            ),
            expected_sent=(("SYSTEM$CANCEL_QUERY('01b-q1')", 1),),
        ),
        RunStatementsCancellationTestCase(
            description="snowflake fails closed when the run's user wasn't recorded",
            adapter=SnowflakeAdapter(),
            principal=None,
            answers=(("CURRENT_USER()", ((("ETL",),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's Snowflake statements stopped: they ran as an "
                    "unrecorded user, this worker is ETL. Run with the same credentials."
                ),
            ),
            expected_sent=(("QUERY_HISTORY", 0),),
        ),
        RunStatementsCancellationTestCase(
            description="databricks fails closed on statements another user ran",
            adapter=DatabricksAdapter(),
            principal="loader@example.com",
            answers=(("current_user()", ((("etl@example.com",),),)),),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's Databricks statements stopped: they ran as "
                    "loader@example.com, this worker is etl@example.com. Run with the same "
                    "credentials."
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_run_statements_when_adapter_cancels_then_reports_whether_they_stopped(
    test_case: RunStatementsCancellationTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    warehouse: ScriptedWarehouse = ScriptedWarehouse(test_case.answers)
    monkeypatch.setattr(test_case.adapter, "query", warehouse.query)
    monkeypatch.setattr(test_case.adapter, "execute", warehouse.execute)
    clock: list[float] = [0.0]
    monkeypatch.setattr(time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(time, "sleep", lambda seconds: clock.__setitem__(0, clock[0] + seconds))

    result: RunStatementsCancellation = test_case.adapter.cancel_run_statements(
        connection=object(),
        run_id=test_case.run_id,
        principal=test_case.principal,
        untagged_statements=test_case.untagged_statements,
    )

    assert result == test_case.expected
    assert {fragment: warehouse.sent(fragment) for fragment, _ in test_case.expected_sent} == dict(
        test_case.expected_sent
    )


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryRunJobsTestCase(
            description="the run's own principal lists only its own jobs and cancels the run's",
            principal="etl@shop.iam",
            worker="etl@shop.iam",
            jobs=(("job_orders", "run-7"), ("job_other", "run-8")),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_all_users=False,
            expected_cancelled=("job_orders",),
        ),
        BigQueryRunJobsTestCase(
            description="another principal's run lists every user's jobs when it may",
            principal=None,
            worker="etl@shop.iam",
            jobs=(("job_orders", "run-7"),),
            expected=RunStatementsCancellation(confirmed=True, cancelled=1),
            expected_all_users=True,
            expected_cancelled=("job_orders",),
        ),
        BigQueryRunJobsTestCase(
            description="another principal's run fails closed naming both when listAll is denied",
            principal="loader@shop.iam",
            worker="etl@shop.iam",
            jobs=(("job_orders", "run-7"),),
            list_all_denied=True,
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's BigQuery jobs stopped: they ran as "
                    "loader@shop.iam, this worker is etl@shop.iam. Listing another principal's "
                    "jobs needs bigquery.jobs.listAll and cancelling them needs "
                    "bigquery.jobs.update; grant both to etl@shop.iam, or run with the same "
                    "credentials."
                ),
            ),
            expected_all_users=True,
            expected_cancelled=(),
        ),
        BigQueryRunJobsTestCase(
            description="another principal's redacted jobs fail closed instead of matching none",
            principal="loader@shop.iam",
            worker="etl@shop.iam",
            jobs=(("job_orders", "run-7"),),
            job_repr=(),
            expected=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's BigQuery jobs stopped: they ran as "
                    "loader@shop.iam, this worker is etl@shop.iam. Listing another principal's "
                    "jobs needs bigquery.jobs.listAll and cancelling them needs "
                    "bigquery.jobs.update; grant both to etl@shop.iam, or run with the same "
                    "credentials."
                ),
            ),
            expected_all_users=True,
            expected_cancelled=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_run_jobs_when_cancelling_then_lists_by_principal_and_label(
    test_case: BigQueryRunJobsTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: BigQueryAdapter = BigQueryAdapter()
    warehouse: ScriptedWarehouse = ScriptedWarehouse(
        (("SESSION_USER()", (((test_case.worker,),),)),)
    )
    monkeypatch.setattr(adapter, "query", warehouse.query)
    clock: list[float] = [0.0]
    monkeypatch.setattr(time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(time, "sleep", lambda seconds: clock.__setitem__(0, clock[0] + seconds))
    client: RunJobsClient = RunJobsClient(
        jobs=tuple(
            ListedJob(
                job_id=job_id,
                location="EU",
                labels={"sqlbuild_run": run},
                api_repr=dict(test_case.job_repr),
            )
            for job_id, run in test_case.jobs
        ),
        list_all_denied=test_case.list_all_denied,
    )

    result: RunStatementsCancellation = adapter.cancel_run_statements(
        connection=type("Connection", (), {"client": client})(),
        run_id=_RUN_ID,
        principal=test_case.principal,
        untagged_statements=0,
    )

    assert result == test_case.expected
    assert set(client.all_users) == {test_case.expected_all_users}
    assert tuple(client.cancelled) == test_case.expected_cancelled


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksRunQueriesTestCase(
            description="every query-history page is read and only the run's statements kept",
            http_path="/sql/1.0/warehouses/abc123",
            responses={
                ("GET", "RUNNING", None): {
                    "res": [
                        {
                            "query_id": "q1",
                            "query_tags": [{"key": "sqlbuild_run_id", "value": "run-7"}],
                        },
                        {
                            "query_id": "q2",
                            "query_tags": [{"key": "sqlbuild_run_id", "value": "run-8"}],
                        },
                    ],
                    "has_next_page": True,
                    "next_page_token": "page-2",
                },
                ("GET", None, "page-2"): {
                    "res": [
                        {
                            "query_id": "q3",
                            "query_tags": [{"key": "sqlbuild_run_id", "value": "run-7"}],
                        },
                        {"query_id": "q4"},
                    ],
                    "has_next_page": False,
                },
            },
            expected_found=("q1", "q3"),
            expected_cancel_url="https://shop.cloud.databricks.com/api/2.0/sql/statements/q1/cancel",
        ),
        DatabricksRunQueriesTestCase(
            description="a legacy SQL warehouse endpoint path reads query history too",
            http_path="/sql/1.0/endpoints/abc123",
            responses={
                ("GET", "RUNNING", None): {
                    "res": [
                        {
                            "query_id": "q1",
                            "query_tags": [{"key": "sqlbuild_run_id", "value": "run-7"}],
                        }
                    ],
                    "has_next_page": False,
                }
            },
            expected_found=("q1",),
            expected_cancel_url="https://shop.cloud.databricks.com/api/2.0/sql/statements/q1/cancel",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_databricks_query_history_pages_when_listing_run_queries_then_reads_every_page(
    test_case: DatabricksRunQueriesTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    import requests

    api: ScriptedRestApi = ScriptedRestApi(test_case.responses)
    monkeypatch.setattr(requests, "request", api.request)
    connection: _DatabricksConnection = _DatabricksConnection(
        object(),
        server_hostname="https://shop.cloud.databricks.com/",
        token="t",
        http_path=test_case.http_path,
    )

    found: tuple[str, ...] = connection.run_queries(run_id=_RUN_ID)
    connection.cancel_statement("q1")

    assert found == test_case.expected_found
    assert api.requested[-1] == ("POST", test_case.expected_cancel_url)


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksHttpPathTestCase(
            description="a cluster connection fails closed, since query history lists no cluster",
            http_path="sql/protocolv1/o/123/0101-abc",
            expected_error=(
                "query history lists only SQL warehouse statements, and this connection's "
                "http_path is not a SQL warehouse; connect through a SQL warehouse"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_databricks_cluster_connection_when_listing_run_queries_then_fails_closed(
    test_case: DatabricksHttpPathTestCase,
) -> None:
    connection: _DatabricksConnection = _DatabricksConnection(
        object(),
        server_hostname="shop.cloud.databricks.com",
        token="t",
        http_path=test_case.http_path,
    )

    with pytest.raises(RunStatementsUnconfirmedError) as raised:
        connection.run_queries(run_id=_RUN_ID)

    assert str(raised.value) == test_case.expected_error


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseQueryErrorTestCase(
            description="clickhouse fails closed when it can't read which user it is",
            adapter=ClickHouseAdapter(),
            expected_result=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's ClickHouse queries stopped: connection reset by peer"
                ),
            ),
        ),
        WarehouseQueryErrorTestCase(
            description="duckdb fails closed when it can't list its attached databases",
            adapter=DuckDbAdapter(),
            expected_result=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's DuckDB statements stopped: connection reset by peer"
                ),
            ),
        ),
        WarehouseQueryErrorTestCase(
            description="bigquery fails closed when it can't read which user it is",
            adapter=BigQueryAdapter(),
            expected_result=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's BigQuery jobs stopped: connection reset by peer"
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_warehouse_query_when_cancelling_then_fails_closed(
    test_case: WarehouseQueryErrorTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    def query(*, connection: object, sql: str, limit: int | None) -> object:
        del connection, sql, limit
        raise RuntimeError("connection reset by peer")

    monkeypatch.setattr(test_case.adapter, "query", query)

    result: RunStatementsCancellation = test_case.adapter.cancel_run_statements(
        connection=object(), run_id=_RUN_ID, principal="etl", untagged_statements=0
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerKillErrorTestCase(
            description="a session that ended before its KILL counts as stopped",
            error_number=6106,
            expected_result=RunStatementsCancellation(confirmed=True, cancelled=1),
        ),
        SqlServerKillErrorTestCase(
            description="any other KILL error fails closed",
            error_number=6102,
            expected_result=RunStatementsCancellation(
                confirmed=False,
                reason=(
                    "can't confirm run run-7's SQL Server sessions stopped: (6102, 'KILL failed')"
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_kill_error_when_sql_server_cancels_then_only_an_ended_session_counts(
    test_case: SqlServerKillErrorTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    import pymssql

    adapter: SqlServerAdapter = SqlServerAdapter()
    warehouse: ScriptedWarehouse = ScriptedWarehouse(
        (("HAS_PERMS_BY_NAME", (((1,),),)), ("dm_exec_sessions", (((55,),), ())))
    )

    def execute(*, connection: object, sql: str) -> None:
        del connection
        error: Exception = pymssql.OperationalError(test_case.error_number, "KILL failed")
        raise SqlStatementExecutionError(sql=sql, error=error)

    monkeypatch.setattr(adapter, "query", warehouse.query)
    monkeypatch.setattr(adapter, "execute", execute)
    clock: list[float] = [0.0]
    monkeypatch.setattr(time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(time, "sleep", lambda seconds: clock.__setitem__(0, clock[0] + seconds))

    result: RunStatementsCancellation = adapter.cancel_run_statements(
        connection=object(), run_id=_RUN_ID, principal="etl", untagged_statements=0
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        LostRunUserTestCase(
            description="snowflake asks only for its user",
            adapter=SnowflakeAdapter(),
            answers=(("CURRENT_USER()", ((("ETL",),),)),),
            expected_user="ETL",
            expected_unsent=("QUERY_HISTORY", "SYSTEM$CANCEL_QUERY"),
        ),
        LostRunUserTestCase(
            description="clickhouse asks only for its user",
            adapter=ClickHouseAdapter(),
            answers=(("SELECT currentUser()", ((("etl",),),)),),
            expected_user="etl",
            expected_unsent=("system.clusters", "system.processes", "KILL QUERY"),
        ),
        LostRunUserTestCase(
            description="duckdb asks nothing of its databases",
            adapter=DuckDbAdapter(),
            answers=(),
            expected_user=None,
            expected_unsent=("duckdb_databases()",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_write_run_starting_when_it_records_its_warehouse_user_then_it_lists_no_statements(
    test_case: LostRunUserTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    warehouse: ScriptedWarehouse = ScriptedWarehouse(test_case.answers)
    monkeypatch.setattr(test_case.adapter, "query", warehouse.query)
    monkeypatch.setattr(test_case.adapter, "execute", warehouse.execute)
    lost: LostRunStatements = _lost_run_statements(test_case.adapter, monkeypatch)

    user: str | None = lost.user()

    assert user == test_case.expected_user, test_case.description
    assert sum(map(warehouse.sent, test_case.expected_unsent)) == 0, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        LostRunCancelErrorTestCase(
            description="snowflake names the error that stopped it listing the lost run",
            adapter=SnowflakeAdapter(),
            expected_reason=(
                f"can't confirm run {_RUN_ID}'s Snowflake statements stopped: "
                "Insufficient privileges"
            ),
        ),
        LostRunCancelErrorTestCase(
            description="clickhouse names the error that stopped it listing the lost run",
            adapter=ClickHouseAdapter(),
            expected_reason=(
                f"can't confirm run {_RUN_ID}'s ClickHouse queries stopped: Insufficient privileges"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_credential_that_cant_list_statements_when_taking_over_a_lost_run_then_the_reason_names_why(
    test_case: LostRunCancelErrorTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    def query(*, connection: object, sql: str, limit: int | None) -> QueryResult:
        del connection, sql, limit
        raise RuntimeError("Insufficient privileges")

    monkeypatch.setattr(test_case.adapter, "query", query)
    lost: LostRunStatements = _lost_run_statements(test_case.adapter, monkeypatch)

    reason: str | None = lost.cancel(run_id=_RUN_ID, principal="etl", untagged_statements=0)

    assert reason == test_case.expected_reason, test_case.description


def _lost_run_statements(
    adapter: BaseAdapter, monkeypatch: pytest.MonkeyPatch
) -> LostRunStatements:
    """A stopper for `adapter` whose connections are placeholders."""

    monkeypatch.setattr(
        "sqlbuild.adapter.contract.classes.lost_run_statements.resolve_target_connection_config",
        lambda **_: {},
    )
    monkeypatch.setattr(adapter, "connect", lambda config: object())
    monkeypatch.setattr(adapter, "close", lambda connection: None)
    return LostRunStatements(
        adapter=adapter, discovered_inputs=None, project_dir=Path("."), target="development"
    )
