"""Each built-in adapter's warehouse statement limit and cancellation at an execution deadline."""

from __future__ import annotations

import math
import re
import threading
import time
from pathlib import Path

import pytest

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.bigquery.classes.bigquery_connection import _BigQueryConnection
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.postgres.classes.postgres_connection import _PostgresConnection
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_connection import _SnowflakeConnection
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_connection import _SqlServerConnection
from sqlbuild.runtime.execution_limits.exceptions import ItemTimeoutError
from sqlbuild.runtime.execution_limits.main.execution_deadline_scope import (
    execution_deadline_scope,
)
from sqlbuild.runtime.execution_limits.main.item_deadline_scope import item_deadline_scope
from sqlbuild.runtime.execution_limits.models import ItemTimeoutPolicy
from sqlbuild.runtime.execution_limits.types import ItemKind
from tests.unit.src.sqlbuild.adapters._test_types import (
    BigQueryJobDeadlineTestCase,
    BigQueryProbeExpiryTestCase,
    BigQueryQueuedJobTestCase,
    BigQueryRefusedJobTestCase,
    QueuedBackstopTestCase,
    StatementCancellationTestCase,
)
from tests.unit.src.sqlbuild.adapters.bigquery.helpers import (
    JOB_LIMITS,
    ExpiringProbeBigQueryJobClient,
    FakeBigQueryJobClient,
    run_bigquery_job,
)
from tests.unit.src.sqlbuild.adapters.helpers import (
    BLOCKING_SQL,
    CancellableJob,
    CancellableJobClient,
    CancellableRawConnection,
    QueuedJob,
    cancel_from_watchdog,
)

_POLICY: ItemTimeoutPolicy = ItemTimeoutPolicy(limit="60s", seconds=60, source="test")
_REQUEST_ID: str = "11111111-1111-4111-8111-111111111111"


@pytest.mark.parametrize(
    "test_case",
    [
        StatementCancellationTestCase(
            description="postgres statement_timeout in milliseconds",
            expected_limit_range=(50_000, 60_000),
            expected_asynchronous=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_postgres_deadline_when_executing_then_statement_timeout_bounds_and_cancel_stops(
    test_case: StatementCancellationTestCase,
) -> None:
    raw: CancellableRawConnection = CancellableRawConnection()
    connection: _PostgresConnection = _PostgresConnection(raw)

    with item_deadline_scope(
        kind=ItemKind.TEST, name="orders", policy=_POLICY, adapter=None, connection=connection
    ):
        cancel_from_watchdog(adapter=PostgresAdapter(), connection=connection, raw=raw)
        outside_transaction: list[str] = list(raw.executed)
        raw.executed.clear()
        _ = connection.execute("BEGIN")
        _ = connection.execute("SELECT 1")
        _ = connection.execute("ROLLBACK")
    in_transaction: list[str] = list(raw.executed)
    raw.executed.clear()
    _ = connection.execute("SELECT 1")

    assert outside_transaction == [BLOCKING_SQL]
    assert in_transaction[0] == "BEGIN"
    assert in_transaction[1].startswith("SET LOCAL statement_timeout = ")
    low, high = test_case.expected_limit_range
    assert low <= int(in_transaction[1].rsplit(" ", 1)[1]) <= high
    assert in_transaction[2:] == ["SELECT 1", "ROLLBACK"]
    assert raw.executed == ["SELECT 1"]
    assert PostgresAdapter.statement_cancellation_is_asynchronous == test_case.expected_asynchronous


@pytest.mark.parametrize(
    "test_case",
    [
        StatementCancellationTestCase(
            description="databricks STATEMENT_TIMEOUT in seconds",
            expected_limit_range=(50, 60),
            expected_asynchronous=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_databricks_deadline_when_executing_then_session_timeout_set_and_cursor_cancelled(
    test_case: StatementCancellationTestCase,
) -> None:
    raw: CancellableRawConnection = CancellableRawConnection()
    connection: _DatabricksConnection = _DatabricksConnection(raw)

    with item_deadline_scope(
        kind=ItemKind.TEST, name="orders", policy=_POLICY, adapter=None, connection=connection
    ):
        cancel_from_watchdog(adapter=DatabricksAdapter(), connection=connection, raw=raw)

    assert raw.executed[0].startswith("SET STATEMENT_TIMEOUT = ")
    low, high = test_case.expected_limit_range
    assert low <= int(raw.executed[0].rsplit(" ", 1)[1]) <= high
    assert (
        DatabricksAdapter.statement_cancellation_is_asynchronous == test_case.expected_asynchronous
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StatementCancellationTestCase(
            description="sql server driver cancel",
            expected_limit_range=(0, 0),
            expected_asynchronous=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_sqlserver_running_statement_when_interrupted_then_driver_cancel_is_called(
    test_case: StatementCancellationTestCase,
) -> None:
    raw: CancellableRawConnection = CancellableRawConnection()
    connection: _SqlServerConnection = _SqlServerConnection(raw, table_index="heap")

    cancel_from_watchdog(adapter=SqlServerAdapter(), connection=connection, raw=raw)

    assert raw.cursors[0].cancelled.is_set()
    assert (
        SqlServerAdapter.statement_cancellation_is_asynchronous == test_case.expected_asynchronous
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StatementCancellationTestCase(
            description="snowflake STATEMENT_TIMEOUT_IN_SECONDS and cancel request",
            expected_limit_range=(50, 60),
            expected_asynchronous=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_running_statement_when_interrupted_then_cancel_request_names_it(
    test_case: StatementCancellationTestCase,
) -> None:
    raw: CancellableRawConnection = CancellableRawConnection()
    connection: _SnowflakeConnection = _SnowflakeConnection(raw)

    with item_deadline_scope(
        kind=ItemKind.TEST, name="orders", policy=_POLICY, adapter=None, connection=connection
    ):
        cancel_from_watchdog(adapter=SnowflakeAdapter(), connection=connection, raw=raw)

    assert raw.cancel_requests == [("SELECT * FROM orders", _REQUEST_ID)]
    statement_params: dict[str, str] | None = raw.cursors[0].statement_params
    assert statement_params is not None
    low, high = test_case.expected_limit_range
    assert low <= int(statement_params["STATEMENT_TIMEOUT_IN_SECONDS"]) <= high
    assert (
        SnowflakeAdapter.statement_cancellation_is_asynchronous == test_case.expected_asynchronous
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StatementCancellationTestCase(
            description="bigquery job timeout and jobs.cancel",
            expected_limit_range=(50_000, 60_000),
            expected_asynchronous=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_deadline_when_executing_then_job_timeout_set_and_job_cancelled(
    test_case: StatementCancellationTestCase,
) -> None:
    client: CancellableJobClient = CancellableJobClient()
    connection: _BigQueryConnection = _BigQueryConnection(client=client, location=None)
    adapter: BigQueryAdapter = BigQueryAdapter()
    blocking_job: CancellableJob = CancellableJob()
    client.job = blocking_job

    def watchdog() -> None:
        assert blocking_job.waiting.wait(timeout=5)
        assert adapter.interrupt_connection(connection) is True

    thread: threading.Thread = threading.Thread(target=watchdog)
    with item_deadline_scope(
        kind=ItemKind.TEST, name="orders", policy=_POLICY, adapter=None, connection=connection
    ):
        thread.start()
        with pytest.raises(RuntimeError, match="statement cancelled"):
            _ = connection.execute("SELECT * FROM orders")
    thread.join(timeout=5)
    client.job = QueuedJob(pending_polls=0, poll_seconds=0.0)
    with execution_deadline_scope(
        max_duration_seconds=60, max_duration="60s", target_name="dev", remediation=None
    ):
        _ = connection.execute("SELECT * FROM orders")

    low, high = test_case.expected_limit_range
    assert client.job_configs[0].job_timeout_ms is None
    assert low <= int(client.job_configs[1].job_timeout_ms) <= high
    assert BigQueryAdapter.statement_cancellation_is_asynchronous == test_case.expected_asynchronous


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryQueuedJobTestCase(
            description="queued job time is excluded from the item running time",
            pending_polls=8,
            poll_seconds=0.05,
            expected_maximum_running_seconds=0.2,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_queued_bigquery_job_when_waiting_then_item_clock_is_stopped(
    test_case: BigQueryQueuedJobTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    client: CancellableJobClient = CancellableJobClient()
    client.job = QueuedJob(pending_polls=test_case.pending_polls, poll_seconds=0.0)
    connection: _BigQueryConnection = _BigQueryConnection(client=client, location=None)
    monkeypatch.setattr(
        "sqlbuild.adapters.bigquery.classes.bigquery_connection.PENDING_JOB_POLL_SECONDS",
        test_case.poll_seconds,
    )

    with item_deadline_scope(
        kind=ItemKind.TEST, name="orders", policy=_POLICY, adapter=None, connection=connection
    ) as deadline:
        _ = connection.execute("SELECT * FROM orders")
        assert deadline is not None
        running: float = deadline.running_seconds()

    assert [config.job_timeout_ms for config in client.job_configs] == [None]
    assert running < test_case.expected_maximum_running_seconds


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryJobDeadlineTestCase(
            description="copy job stops at the build limit",
            operation="copy",
            limit="build",
            layouts_differ=False,
            expected_timeouts=[1],
            expected_deleted=(),
        ),
        BigQueryJobDeadlineTestCase(
            description="seed load job stops at the build limit",
            operation="load",
            limit="build",
            layouts_differ=False,
            expected_timeouts=[1],
            expected_deleted=(),
        ),
        BigQueryJobDeadlineTestCase(
            description="SQLLoad Parquet load job stops at the build limit",
            operation="parquet",
            limit="build",
            layouts_differ=False,
            expected_timeouts=[1],
            expected_deleted=(),
        ),
        BigQueryJobDeadlineTestCase(
            description="SQLLoad Parquet load job without any limit has no timeout",
            operation="parquet",
            limit="none",
            layouts_differ=False,
            expected_timeouts=[None],
            expected_deleted=(),
        ),
        BigQueryJobDeadlineTestCase(
            description="copy job replacing a differently clustered table drops it first",
            operation="copy",
            limit="build",
            layouts_differ=True,
            expected_timeouts=[1],
            expected_deleted=("example-project.marts.orders",),
        ),
        BigQueryJobDeadlineTestCase(
            description="copy job under only an item limit has no timeout",
            operation="copy",
            limit="item",
            layouts_differ=False,
            expected_timeouts=[None],
            expected_deleted=(),
        ),
        BigQueryJobDeadlineTestCase(
            description="seed load job without any limit has no timeout",
            operation="load",
            limit="none",
            layouts_differ=False,
            expected_timeouts=[None],
            expected_deleted=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_build_limit_when_copying_or_loading_then_the_job_times_out_at_it(
    test_case: BigQueryJobDeadlineTestCase, tmp_path: Path
) -> None:
    client: FakeBigQueryJobClient = FakeBigQueryJobClient(layouts_differ=test_case.layouts_differ)
    seed_path: Path = tmp_path / "orders.csv"
    _ = seed_path.write_text("order_id\n1\n", encoding="utf-8")

    with JOB_LIMITS[test_case.limit]():
        run_bigquery_job(
            operation=test_case.operation,
            adapter=BigQueryAdapter(),
            connection=_BigQueryConnection(client=client, location=None),
            seed_path=seed_path,
        )

    minutes: list[int | None] = [
        config.job_timeout_ms and math.ceil(int(config.job_timeout_ms) / 60_000)
        for config in client.job_configs
    ]
    assert (minutes, tuple(client.deleted)) == (
        test_case.expected_timeouts,
        test_case.expected_deleted,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryRefusedJobTestCase(description="copy job", operation="copy", layouts_differ=False),
        BigQueryRefusedJobTestCase(
            description="copy job onto a differently clustered table keeps the table",
            operation="copy",
            layouts_differ=True,
        ),
        BigQueryRefusedJobTestCase(
            description="seed load job", operation="load", layouts_differ=False
        ),
        BigQueryRefusedJobTestCase(
            description="SQLLoad Parquet load job", operation="parquet", layouts_differ=False
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_expired_limit_when_copying_or_loading_then_nothing_is_submitted_or_dropped(
    test_case: BigQueryRefusedJobTestCase, tmp_path: Path
) -> None:
    client: FakeBigQueryJobClient = FakeBigQueryJobClient(layouts_differ=test_case.layouts_differ)
    seed_path: Path = tmp_path / "orders.csv"
    _ = seed_path.write_text("order_id\n1\n", encoding="utf-8")

    with JOB_LIMITS["expired item"](), pytest.raises(ItemTimeoutError):
        run_bigquery_job(
            operation=test_case.operation,
            adapter=BigQueryAdapter(),
            connection=_BigQueryConnection(client=client, location=None),
            seed_path=seed_path,
        )

    assert (tuple(client.job_configs), tuple(client.deleted)) == test_case.expected_submitted


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryProbeExpiryTestCase(
            description="a differently clustered destination is dropped, then still replaced",
            layouts_differ=True,
            expected_submitted=1,
            expected_deleted=("example-project.marts.orders",),
        ),
        BigQueryProbeExpiryTestCase(
            description="a destination with the same layout is replaced in place",
            layouts_differ=False,
            expected_submitted=1,
            expected_deleted=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_item_limit_running_out_while_probing_the_layout_when_copying_then_the_dropped_table_is_still_replaced(
    test_case: BigQueryProbeExpiryTestCase, tmp_path: Path
) -> None:
    client: ExpiringProbeBigQueryJobClient = ExpiringProbeBigQueryJobClient(
        layouts_differ=test_case.layouts_differ
    )

    with JOB_LIMITS["item"]():
        run_bigquery_job(
            operation="copy",
            adapter=BigQueryAdapter(),
            connection=_BigQueryConnection(client=client, location=None),
            seed_path=tmp_path / "orders.csv",
        )

    assert (len(client.job_configs), tuple(client.deleted)) == (
        test_case.expected_submitted,
        test_case.expected_deleted,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        QueuedBackstopTestCase(
            description="snowflake",
            adapter_type=SnowflakeAdapter,
            connection_factory=_SnowflakeConnection,
            expected_server_limit_seconds=1,
            expected_backstop_seconds=31.0,
            expected_cut_off=False,
        ),
        QueuedBackstopTestCase(
            description="databricks SQL warehouse",
            adapter_type=DatabricksAdapter,
            connection_factory=lambda raw: _DatabricksConnection(
                raw, http_path="/sql/1.0/warehouses/orders"
            ),
            expected_server_limit_seconds=1,
            expected_backstop_seconds=31.0,
            expected_cut_off=False,
        ),
        QueuedBackstopTestCase(
            description="databricks cluster, which ignores STATEMENT_TIMEOUT, keeps the bare limit",
            adapter_type=DatabricksAdapter,
            connection_factory=lambda raw: _DatabricksConnection(
                raw, http_path="sql/protocolv1/o/1/0101-orders"
            ),
            expected_server_limit_seconds=1,
            expected_backstop_seconds=1.0,
            expected_cut_off=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_statement_queued_1s_then_running_half_a_second_under_a_1s_item_limit_when_the_backstop_watches_then_only_a_limit_without_queueing_gives_grace(
    test_case: QueuedBackstopTestCase,
) -> None:
    raw: CancellableRawConnection = CancellableRawConnection()
    connection: _SnowflakeConnection | _DatabricksConnection = test_case.connection_factory(raw)
    policy: ItemTimeoutPolicy = ItemTimeoutPolicy(limit="1s", seconds=1, source="test")

    with item_deadline_scope(
        kind=ItemKind.MODEL,
        name="orders",
        policy=policy,
        adapter=test_case.adapter_type(),
        connection=connection,
    ) as deadline:
        assert deadline is not None
        _ = connection.execute("SELECT 1")
        sent: str = " ".join(raw.executed) + str(raw.cursors[-1].statement_params)
        server_limit: int = int(re.findall(r"TIMEOUT\D+(\d+)", sent)[0])
        backstop: float = policy.seconds + deadline._grace
        deadline.statement_started()
        time.sleep(1.5)
        cut_off: bool = deadline.expired
        deadline.statement_finished(query_id=None)

    assert (server_limit, backstop, cut_off) == (
        test_case.expected_server_limit_seconds,
        test_case.expected_backstop_seconds,
        test_case.expected_cut_off,
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
