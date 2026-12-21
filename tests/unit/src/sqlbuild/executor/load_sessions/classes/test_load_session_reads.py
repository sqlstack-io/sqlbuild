from __future__ import annotations

from pathlib import Path
from typing import Any

import pyarrow
import pytest

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.exceptions import LoadSessionError
from tests.unit.src.sqlbuild.executor.load_sessions.classes._test_types import (
    BigQueryArrowTestCase,
    DatabricksArrowTestCase,
    RefusedCallTestCase,
    SnowflakeStageTestCase,
)
from tests.unit.src.sqlbuild.executor.load_sessions.classes.helpers import (
    FakeArrowBigQueryClient,
    FakeArrowCursor,
    FakeArrowRows,
    FakeBigQueryConnection,
    FakeDatabricksConnection,
    FakeStorageClient,
    arrow_batch,
    written_arrow,
)

_QUERY: str = "SELECT id, label FROM analytics.orders"
_SCHEMA: Any = pyarrow.schema([("id", pyarrow.int64()), ("label", pyarrow.string())])


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksArrowTestCase(
            description="every fetched table is written, in order",
            tables=[[3, 1], [2]],
            expected_ids=[3, 1, 2],
            expected_fetch_count=3,
        ),
        DatabricksArrowTestCase(
            description="an empty result still writes a file with the result's schema",
            tables=[],
            expected_ids=[],
            expected_fetch_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_databricks_query_when_read_as_arrow_then_one_ipc_file_holds_its_rows(
    test_case: DatabricksArrowTestCase, tmp_path: Path
) -> None:
    cursor: FakeArrowCursor = FakeArrowCursor(
        tables=[
            pyarrow.Table.from_batches([arrow_batch(ids=ids, schema=_SCHEMA)])
            for ids in test_case.tables
        ],
        schema=_SCHEMA,
    )
    connection: FakeDatabricksConnection = FakeDatabricksConnection(cursor=cursor)
    session: LoadSession = LoadSession(adapter=DatabricksAdapter(), connection=connection)

    count: int | None = session.query_arrow(query=_QUERY, folder=str(tmp_path))

    names, table = written_arrow(tmp_path)
    assert count is None
    assert connection.executed == [_QUERY]
    assert names == ["part-0.arrow"]
    assert table.schema == _SCHEMA
    assert table.column("id").to_pylist() == test_case.expected_ids
    assert len(cursor.fetch_sizes) == test_case.expected_fetch_count
    assert cursor.closed


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryArrowTestCase(
            description="every batch is written, in order",
            batches=[[5], [4, 6]],
            total_rows=3,
            expected_schema=_SCHEMA,
            expected_rows=[
                {"id": 5, "label": "row-5"},
                {"id": 4, "label": "row-4"},
                {"id": 6, "label": "row-6"},
            ],
            expected_count=3,
        ),
        BigQueryArrowTestCase(
            description="a result with no batches writes an empty file",
            batches=[],
            total_rows=0,
            expected_schema=pyarrow.schema([]),
            expected_rows=[],
            expected_count=0,
        ),
        BigQueryArrowTestCase(
            description="the count is the result's total_rows, not the rows written, so SQLLoad catches a read cut short",
            batches=[[5]],
            total_rows=2,
            expected_schema=_SCHEMA,
            expected_rows=[{"id": 5, "label": "row-5"}],
            expected_count=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bigquery_query_when_read_as_arrow_then_it_reads_through_the_storage_api(
    test_case: BigQueryArrowTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from google.cloud import bigquery_storage

    opened: list[FakeStorageClient] = []

    def storage_client(*, credentials: object) -> FakeStorageClient:
        opened.append(FakeStorageClient(credentials=credentials))
        return opened[-1]

    monkeypatch.setattr(bigquery_storage, "BigQueryReadClient", storage_client)
    rows: FakeArrowRows = FakeArrowRows(
        batches=[arrow_batch(ids=ids, schema=_SCHEMA) for ids in test_case.batches],
        total_rows=test_case.total_rows,
    )
    client: FakeArrowBigQueryClient = FakeArrowBigQueryClient(rows=rows)
    session: LoadSession = LoadSession(
        adapter=BigQueryAdapter(), connection=FakeBigQueryConnection(client=client)
    )

    count: int | None = session.query_arrow(query=_QUERY, folder=str(tmp_path))

    names, table = written_arrow(tmp_path)
    assert count == test_case.expected_count
    assert client.queries == [_QUERY]
    (storage,) = opened
    assert storage.credentials is client._credentials
    assert rows.storage_clients == [storage]
    assert storage.closed
    assert names == ["part-0.arrow"]
    assert table.schema == test_case.expected_schema
    assert table.to_pylist() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeStageTestCase(
            description="a plain folder is quoted as a file URI",
            folder_name="run",
            expected_location="run",
        ),
        SnowflakeStageTestCase(
            description="a quote in the folder's path is escaped",
            folder_name="o'neil",
            expected_location="o\\'neil",
        ),
        SnowflakeStageTestCase(
            description="a backslash in the folder's path is escaped",
            folder_name="back\\slash",
            expected_location="back\\\\slash",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_snowflake_stage_folder_when_downloading_then_one_get_fetches_it_into_the_folder(
    test_case: SnowflakeStageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    executed: list[str] = []
    monkeypatch.setattr(
        adapter, "execute", lambda *, connection, sql: executed.append(sql), raising=False
    )
    session: LoadSession = LoadSession(adapter=adapter, connection=object())
    folder: Path = tmp_path / test_case.folder_name

    session.stage_files(stage="@~/sqlload_unload/run_1/", folder=str(folder))

    assert executed == [
        f"GET @~/sqlload_unload/run_1/ 'file://{tmp_path.as_posix()}/{test_case.expected_location}/'"
    ]


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedCallTestCase(
            description="a DuckDB session has no stage to download",
            call="stage_files",
            arguments={"stage": "@~/x/"},
            expected_message="a duckdb session cannot download a stage's files",
        ),
        RefusedCallTestCase(
            description="a DuckDB session has no bulk Arrow read",
            call="query_arrow",
            arguments={"query": _QUERY},
            expected_message="a duckdb session cannot read a query's result as Arrow",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_without_the_call_when_called_then_the_session_refuses(
    test_case: RefusedCallTestCase, tmp_path: Path
) -> None:
    session: LoadSession = LoadSession(adapter=DuckDbAdapter(), connection=object())

    with pytest.raises(LoadSessionError, match=test_case.expected_message):
        getattr(session, test_case.call)(folder=str(tmp_path), **test_case.arguments)

    assert list(tmp_path.iterdir()) == []
