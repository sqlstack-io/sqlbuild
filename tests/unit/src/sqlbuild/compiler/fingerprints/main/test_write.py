from __future__ import annotations

import re
from dataclasses import replace
from unittest.mock import Mock

import pytest

from sqlbuild._native import Fingerprint, write_fingerprint, write_fingerprints
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.unit.src.sqlbuild.compiler.fingerprints.main._test_types import (
    WriteFingerprintBatchTestCase,
    WriteFingerprintNonRetryableTestCase,
    WriteFingerprintPartialFailureTestCase,
    WriteFingerprintRetryExhaustionTestCase,
    WriteFingerprintRetryTestCase,
)
from tests.unit.src.sqlbuild.compiler.fingerprints.main.helpers import (
    FakeFingerprintWriteExecute,
    FlakyFingerprintWriteExecute,
    RecordingSleeper,
    build_write_test_fingerprint,
    render_qualified_name,
)

FINGERPRINT_WRITE_ATTEMPTS: int = 10
FINGERPRINT_BACKOFF_SECONDS: tuple[float, float] = (0.05, 2.0)


@pytest.mark.parametrize(
    "test_case",
    (
        WriteFingerprintBatchTestCase(
            description="bounds batches by row count",
            fingerprint_count=101,
            definition_size=10,
            expected_rows_per_insert=(50, 50, 1),
            expected_progress=((50, 101), (100, 101), (101, 101)),
        ),
        WriteFingerprintBatchTestCase(
            description="bounds batches by rendered byte size",
            fingerprint_count=2,
            definition_size=300_000,
            expected_rows_per_insert=(1, 1),
            expected_progress=((1, 2), (2, 2)),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_fingerprints_when_writing_then_creates_once_and_inserts_bounded_batches(
    test_case: WriteFingerprintBatchTestCase,
) -> None:
    execute: FakeFingerprintWriteExecute = FakeFingerprintWriteExecute()
    fingerprints: tuple[Fingerprint, ...] = tuple(
        replace(
            build_write_test_fingerprint(node_name=f"orders_{index}"),
            definition="x" * test_case.definition_size,
        )
        for index in range(test_case.fingerprint_count)
    )
    progress: list[tuple[int, int]] = []

    write_fingerprints(
        connection=object(),
        execute=execute,
        database=None,
        schema="analytics",
        fingerprints=fingerprints,
        render_qualified_name=render_qualified_name,
        render_framework_type=DuckDbAdapter().render_framework_type,
        on_progress=lambda completed, total: progress.append((completed, total)),
    )

    insert_statements: tuple[str, ...] = tuple(execute.executed_sql[1:])
    assert execute.executed_sql[0].startswith("CREATE TABLE")
    assert tuple(sql.count("), (") + 1 for sql in insert_statements) == (
        test_case.expected_rows_per_insert
    )
    assert tuple(progress) == test_case.expected_progress


@pytest.mark.parametrize(
    "test_case",
    (
        WriteFingerprintPartialFailureTestCase(
            description="only confirms rows from completed batches",
            fingerprint_count=51,
            expected_execute_count=3,
            expected_progress=((50, 51),),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_later_batch_failure_when_writing_then_progress_only_confirms_completed_rows(
    test_case: WriteFingerprintPartialFailureTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    execute: Mock = Mock(
        side_effect=(
            None,
            None,
            RuntimeError("warehouse request interrupted"),
        )
    )
    monkeypatch.setattr("time.sleep", lambda _: None)
    progress: list[tuple[int, int]] = []

    with pytest.raises(RuntimeError, match="warehouse request interrupted"):
        write_fingerprints(
            connection=object(),
            execute=execute,
            database=None,
            schema="analytics",
            fingerprints=tuple(
                build_write_test_fingerprint(node_name=f"orders_{index}")
                for index in range(test_case.fingerprint_count)
            ),
            render_qualified_name=render_qualified_name,
            render_framework_type=DuckDbAdapter().render_framework_type,
            on_progress=lambda completed, total: progress.append((completed, total)),
        )

    assert execute.call_count == test_case.expected_execute_count
    assert execute.call_args_list[0].kwargs["sql"].startswith("CREATE TABLE")
    assert execute.call_args_list[1].kwargs["sql"].startswith("INSERT INTO")
    assert tuple(progress) == test_case.expected_progress


@pytest.mark.parametrize(
    "test_case",
    [
        WriteFingerprintRetryTestCase(
            description="retries once past a concurrent create conflict and inserts the row",
            failing_create_attempts=1,
            error_message='Catalog write-write conflict on create with "_sqlbuild_fingerprints"',
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a Postgres serialization failure",
            failing_create_attempts=1,
            error_message="could not serialize access due to concurrent update",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a BigQuery concurrent update",
            failing_create_attempts=1,
            error_message="Transaction is aborted due to concurrent update against table main._sqlbuild_fingerprints",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a Snowflake lock wait",
            failing_create_attempts=1,
            error_message="Statement was aborted because the number of waiters for this lock exceeds the 20 statements limit",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a SQL Server deadlock",
            failing_create_attempts=1,
            error_message="Transaction (Process ID 52) was deadlocked on lock resources with another process and has been chosen as the deadlock victim",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a SQLite lock",
            failing_create_attempts=1,
            error_message="SQLite database 'warehouse.sqlite' is locked by another writer (waited 5s)",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a Databricks concurrent commit",
            failing_create_attempts=1,
            error_message="[DELTA_CONCURRENT_APPEND] ConcurrentAppendException: Files were added by a concurrent update",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a DuckDB insert transaction conflict",
            failing_create_attempts=1,
            error_message='TransactionContext Error: Transaction conflict: attempting to insert into table "_sqlbuild_fingerprints" but it has been altered by a different transaction',
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a Postgres concurrent create",
            failing_create_attempts=1,
            error_message='duplicate key value violates unique constraint "pg_type_typname_nsp_index"',
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a SQL Server concurrent create",
            failing_create_attempts=1,
            error_message="There is already an object named '_sqlbuild_fingerprints' in the database.",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries a Databricks concurrent create",
            failing_create_attempts=1,
            error_message="[DELTA_PROTOCOL_CHANGED] ProtocolChangedException: The protocol version of the Delta table has been changed by a concurrent update",
            expected_create_attempts=2,
            expected_insert_count=1,
            expected_sleep_count=1,
        ),
        WriteFingerprintRetryTestCase(
            description="retries through repeated conflicts up to the attempt budget",
            failing_create_attempts=FINGERPRINT_WRITE_ATTEMPTS - 1,
            error_message='Catalog write-write conflict on create with "_sqlbuild_fingerprints"',
            expected_create_attempts=FINGERPRINT_WRITE_ATTEMPTS,
            expected_insert_count=1,
            expected_sleep_count=FINGERPRINT_WRITE_ATTEMPTS - 1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_transient_write_conflicts_when_writing_fingerprint_then_retries_until_insert(
    test_case: WriteFingerprintRetryTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: DuckDbAdapter = DuckDbAdapter()
    execute: FlakyFingerprintWriteExecute = FlakyFingerprintWriteExecute(
        failing_create_attempts=test_case.failing_create_attempts,
        error_message=test_case.error_message,
    )
    sleeper: RecordingSleeper = RecordingSleeper()
    monkeypatch.setattr("time.sleep", sleeper)

    _ = write_fingerprint(
        connection=object(),
        execute=execute,
        database=None,
        schema="main",
        fingerprint=build_write_test_fingerprint(),
        render_qualified_name=render_qualified_name,
        render_framework_type=adapter.render_framework_type,
    )

    insert_count: int = sum(
        sql.startswith("INSERT INTO main._sqlbuild_fingerprints") for sql in execute.executed_sql
    )
    assert execute.create_attempts == test_case.expected_create_attempts
    assert insert_count == test_case.expected_insert_count
    assert len(sleeper.sleep_seconds) == test_case.expected_sleep_count
    first, longest = FINGERPRINT_BACKOFF_SECONDS
    backoffs: list[float] = [
        min(longest, first * 2**attempt) for attempt in range(len(sleeper.sleep_seconds))
    ]
    assert all(
        backoff / 2 <= pause <= backoff
        for pause, backoff in zip(sleeper.sleep_seconds, backoffs, strict=True)
    )


@pytest.mark.parametrize(
    "test_case",
    [
        WriteFingerprintRetryExhaustionTestCase(
            description="raises the final error once the retry budget is exhausted",
            error_message='Catalog write-write conflict on create with "_sqlbuild_fingerprints"',
            expected_create_attempts=FINGERPRINT_WRITE_ATTEMPTS,
            expected_insert_count=0,
            expected_error_fragment="Catalog write-write conflict",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_persistent_write_conflicts_when_writing_fingerprint_then_raises_after_budget(
    test_case: WriteFingerprintRetryExhaustionTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: DuckDbAdapter = DuckDbAdapter()
    execute: FlakyFingerprintWriteExecute = FlakyFingerprintWriteExecute(
        failing_create_attempts=FINGERPRINT_WRITE_ATTEMPTS,
        error_message=test_case.error_message,
    )
    sleeper: RecordingSleeper = RecordingSleeper()
    monkeypatch.setattr("time.sleep", sleeper)

    with pytest.raises(RuntimeError) as error_info:
        _ = write_fingerprint(
            connection=object(),
            execute=execute,
            database=None,
            schema="main",
            fingerprint=build_write_test_fingerprint(),
            render_qualified_name=render_qualified_name,
            render_framework_type=adapter.render_framework_type,
        )

    insert_count: int = sum(
        sql.startswith("INSERT INTO main._sqlbuild_fingerprints") for sql in execute.executed_sql
    )
    assert test_case.expected_error_fragment in str(error_info.value)
    assert execute.create_attempts == test_case.expected_create_attempts
    assert insert_count == test_case.expected_insert_count


@pytest.mark.parametrize(
    "test_case",
    [
        WriteFingerprintNonRetryableTestCase(
            description="fails a permission error at once",
            error_message="Permission denied for schema main",
            expected_create_attempts=1,
            expected_insert_count=0,
            expected_sleep_count=0,
        ),
        WriteFingerprintNonRetryableTestCase(
            description="fails a missing schema at once",
            error_message="Catalog Error: Schema with name main does not exist!",
            expected_create_attempts=1,
            expected_insert_count=0,
            expected_sleep_count=0,
        ),
        WriteFingerprintNonRetryableTestCase(
            description="fails a full disk at once",
            error_message="IO Error: No space left on device",
            expected_create_attempts=1,
            expected_insert_count=0,
            expected_sleep_count=0,
        ),
        WriteFingerprintNonRetryableTestCase(
            description="fails a type error at once",
            error_message="Conversion Error: Could not convert string to TIMESTAMP",
            expected_create_attempts=1,
            expected_insert_count=0,
            expected_sleep_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_non_conflict_error_when_writing_fingerprint_then_fails_on_first_attempt(
    test_case: WriteFingerprintNonRetryableTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: DuckDbAdapter = DuckDbAdapter()
    execute: FlakyFingerprintWriteExecute = FlakyFingerprintWriteExecute(
        failing_create_attempts=FINGERPRINT_WRITE_ATTEMPTS,
        error_message=test_case.error_message,
    )
    sleeper: RecordingSleeper = RecordingSleeper()
    monkeypatch.setattr("time.sleep", sleeper)

    with pytest.raises(RuntimeError, match=re.escape(test_case.error_message)):
        _ = write_fingerprint(
            connection=object(),
            execute=execute,
            database=None,
            schema="main",
            fingerprint=build_write_test_fingerprint(),
            render_qualified_name=render_qualified_name,
            render_framework_type=adapter.render_framework_type,
        )

    insert_count: int = sum(
        sql.startswith("INSERT INTO main._sqlbuild_fingerprints") for sql in execute.executed_sql
    )
    assert execute.create_attempts == test_case.expected_create_attempts
    assert insert_count == test_case.expected_insert_count
    assert len(sleeper.sleep_seconds) == test_case.expected_sleep_count
