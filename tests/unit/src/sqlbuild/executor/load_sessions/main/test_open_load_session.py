from __future__ import annotations

import json
import re
import tempfile
import threading
from pathlib import Path
from typing import Any, cast

import pytest

from sqlbuild._native import (
    plan_sqlload_project,
    resolve_adapter,
    run_sqlload_project,
    sqlload_memory_budget,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.observed_connection import ObservedConnection
from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.executor.load_sessions.constants import PYTHON_TABLE_LOADS, SOURCE_LOADS
from sqlbuild.executor.load_sessions.exceptions import LoadSessionError
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.observability import invocation_scope
from sqlbuild.runtime.query_tags.main.invocation_tags_scope import (
    invocation_tags_scope,
)
from sqlbuild.runtime.query_tags.main.statement_tags import statement_tags
from tests.unit.src.sqlbuild.executor.load_sessions.main._test_types import (
    CommittedRowsTestCase,
    DatabricksSinkSessionTestCase,
    DatabricksVolumeTestCase,
    InPlaceLoadTestCase,
    LoadSessionTagsTestCase,
    SessionLoadTestCase,
    SharedMemoryTestCase,
    TableDoneTestCase,
    UnsupportedAdapterTestCase,
)
from tests.unit.src.sqlbuild.executor.load_sessions.main.helpers import (
    RecordingDatabricks,
    RecordingSnowflake,
    committed_totals,
    load_errors,
    reserved_while_loading,
    stub_bucket,
    table_outcomes,
)

_PROJECT_HEAD: str = """
default_target = "dev"

[connections.landing]
kind = "filesystem"
root = "{root}"

[targets.dev]
connection = "warehouse"
loader_schema = "raw"
"""
_SESSION_SINK_PROJECT: str = """
default_target = "serving"

[connections.files]
kind = "filesystem"
root = "{root}"

[targets.serving]
connection = "files"

[sources.orders]
kind = "session"
connection = "warehouse"

[sources.orders.tables.orders]
name = "orders"
sql = "SELECT 1 AS id"
write_strategy = "replace"
"""
_APPEND_SOURCE: str = """
[sources.{name}]
kind = "files"
connection = "landing"
path = "{name}/"
format = "csv"
write_strategy = "append"
"""
_LAKE_PROJECT: str = """
default_target = "dev"

[connections.lake]
kind = "s3"
bucket = "lake-bucket"
region = "us-east-1"
endpoint = "{endpoint}"

[targets.dev]
connection = "warehouse"
loader_schema = "RAW"

[sources.orders]
kind = "files"
connection = "lake"
path = "src/"
format = "csv"
write_strategy = "append"
"""
_EXISTING_STAGE: dict[str, str] = {
    "type": "external_stage",
    "url": "s3://lake-bucket/",
    "name": "DB.RAW.LAKE_STAGE",
    "region": "us-east-1",
    "endpoint": "ENDPOINT",
}
_PUT: str = "PUT 'file://"
_FROM_STAGE: str = "FROM @DB.RAW.LAKE_STAGE/src/"
_PROJECT: str = """
default_target = "dev"

[connections.landing]
kind = "filesystem"
root = "{root}"

[targets.dev]
connection = "warehouse"
loader_schema = "raw"

[sources.orders]
kind = "files"
connection = "landing"
path = "orders/"
format = "csv"
write_strategy = "merge"
unique_key = ["id"]
order = "path"
"""


@pytest.mark.parametrize(
    "test_case",
    [
        SessionLoadTestCase(
            description="a merge loads each file through SQLBuild's DuckDB connection",
            files=(
                ("1.csv", "id,name\n1,first\n2,second\n"),
                ("2.csv", "id,name\n2,second again\n3,third\n"),
            ),
            expected_rows=((1, "first"), (2, "second again"), (3, "third")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_csv_files_when_loading_through_a_load_session_then_the_table_holds_the_merged_rows(
    test_case: SessionLoadTestCase, tmp_path: Path
) -> None:
    landing: Path = tmp_path / "landing" / "orders"
    landing.mkdir(parents=True)
    adapter: BaseAdapter = resolve_adapter(adapter_name="duckdb")
    connection: Any = adapter.connect({"database": str(tmp_path / "warehouse.duckdb")})
    project: str = _PROJECT.format(root=(tmp_path / "landing").as_posix())
    errors: list[str | None] = []
    for file_name, text in test_case.files:
        (landing / file_name).write_text(text)
        errors.extend(load_errors(project=project, adapter=adapter, base_connection=connection))

    result: QueryResult = adapter.query(
        connection=connection, sql="SELECT id, name FROM raw.orders ORDER BY id", limit=None
    )

    assert errors == [None] * len(test_case.files), test_case.description
    assert result.rows == test_case.expected_rows, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        CommittedRowsTestCase(
            description="three tables' threads report one load's rising committed total",
            sources=(
                ("orders", "id,name\n1,a\n2,b\n3,c\n"),
                ("customers", "id,name\n1,a\n2,b\n"),
                ("products", "id,name\n1,a\n"),
            ),
            expected_final_total=6,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_of_several_tables_when_rows_commit_then_on_rows_hears_its_rising_total(
    test_case: CommittedRowsTestCase, tmp_path: Path
) -> None:
    adapter: BaseAdapter = resolve_adapter(adapter_name="duckdb")
    connection: Any = adapter.connect({"database": str(tmp_path / "warehouse.duckdb")})
    project: str = _PROJECT_HEAD.format(root=(tmp_path / "landing").as_posix())
    for name, text in test_case.sources:
        landing: Path = tmp_path / "landing" / name
        landing.mkdir(parents=True)
        (landing / "1.csv").write_text(text)
        project += _APPEND_SOURCE.format(name=name)

    totals, threads = committed_totals(project=project, adapter=adapter, base_connection=connection)

    assert totals == sorted(totals), totals
    assert totals[-1] == test_case.expected_final_total, totals
    assert threading.get_ident() not in threads


@pytest.mark.parametrize(
    "test_case",
    [
        SharedMemoryTestCase(
            description="two loads running at once reserve twice what one reserves alone, "
            "from one budget, and release it all",
            loads=2,
            expected_reserved_multiple=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loads_running_at_once_when_they_reserve_memory_then_they_share_one_process_budget(
    test_case: SharedMemoryTestCase, tmp_path: Path
) -> None:
    project: str = _PROJECT_HEAD.format(root="landing") + _APPEND_SOURCE.format(name="orders")
    alone: list[int] = reserved_while_loading(
        project=project, folder=tmp_path / "alone", barrier=threading.Barrier(1)
    )
    barrier: threading.Barrier = threading.Barrier(test_case.loads, timeout=60)
    together: list[list[int]] = [[] for _ in range(test_case.loads)]

    def load(index: int) -> None:
        together[index] = reserved_while_loading(
            project=project, folder=tmp_path / f"at_once_{index}", barrier=barrier
        )

    threads: list[threading.Thread] = [
        threading.Thread(target=load, args=(index,)) for index in range(test_case.loads)
    ]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    budget: dict[str, int] | None = sqlload_memory_budget()

    assert budget is not None
    assert alone and alone == [alone[0]] * len(alone) and alone[0] > 0, alone
    expected: int = alone[0] * test_case.expected_reserved_multiple
    assert together == [[expected] * len(alone)] * test_case.loads, (alone, together)
    assert expected <= budget["bytes"], (alone, budget)
    assert budget["reserved"] == 0, budget


@pytest.mark.parametrize(
    "test_case",
    [
        TableDoneTestCase(
            description="each table is heard once, with its own rows, as it finishes",
            sources=(
                ("orders", "id,name\n1,a\n2,b\n3,c\n"),
                ("customers", "id,name\n1,a\n2,b\n"),
                ("products", "id,name\n1,a\n"),
            ),
            setup="select 1",
            expected_outcomes={
                "raw.orders": (3, False),
                "raw.customers": (2, False),
                "raw.products": (1, False),
            },
        ),
        TableDoneTestCase(
            description="a table whose destination clashes with its source is heard failed, "
            "with the report's error, and the others still load",
            sources=(
                ("orders", "id,name\n1,a\n2,b\n3,c\n"),
                ("clashing", "id,name\n1,a\n"),
            ),
            setup="create schema raw; create table raw.clashing (id date, name varchar)",
            expected_outcomes={
                "raw.orders": (3, False),
                "raw.clashing": (None, True),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_of_several_tables_when_each_finishes_then_on_table_hears_its_outcome(
    test_case: TableDoneTestCase, tmp_path: Path
) -> None:
    adapter: BaseAdapter = resolve_adapter(adapter_name="duckdb")
    connection: Any = adapter.connect({"database": str(tmp_path / "warehouse.duckdb")})
    connection.execute(test_case.setup)
    project: str = _PROJECT_HEAD.format(root=(tmp_path / "landing").as_posix())
    for name, text in test_case.sources:
        landing: Path = tmp_path / "landing" / name
        landing.mkdir(parents=True)
        (landing / "1.csv").write_text(text)
        project += _APPEND_SOURCE.format(name=name)

    heard, reported = table_outcomes(project=project, adapter=adapter, base_connection=connection)

    assert len(heard) == len(test_case.expected_outcomes), heard
    assert {table: (rows, error is not None) for table, rows, error in heard} == (
        test_case.expected_outcomes
    ), heard
    assert sorted(heard, key=str) == sorted(reported, key=str), (heard, reported)


@pytest.mark.parametrize(
    "test_case",
    [
        UnsupportedAdapterTestCase(
            description="SQLite can't hold loaded tables yet",
            adapter_name="sqlite",
            expected_error_fragment="loads and loaders can't write to sqlite yet",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_adapter_sqlload_cant_load_into_when_running_then_the_error_names_it(
    test_case: UnsupportedAdapterTestCase, tmp_path: Path
) -> None:
    project: str = _PROJECT.format(root=tmp_path.as_posix())

    with pytest.raises(RuntimeError, match=test_case.expected_error_fragment):
        run_sqlload_project(
            project=project,
            sessions={
                "warehouse": {
                    "adapter": test_case.adapter_name,
                    "database": None,
                    "opener": None,
                    "description": "",
                    "supports": [],
                    "options": "{}",
                }
            },
            plan=([], [], False),
        )


@pytest.mark.parametrize(
    "test_case",
    [
        LoadSessionTagsTestCase(
            description="statements from SQLLoad's threads name the build's command and target",
            expected_tags={
                "app": "sqlbuild",
                "command": "build",
                "target": "dev",
                "invocation_id": "i-1",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_scope_when_sqlload_loads_then_its_statements_carry_the_build_tags(
    test_case: LoadSessionTagsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    landing: Path = tmp_path / "landing" / "orders"
    landing.mkdir(parents=True)
    (landing / "1.csv").write_text("id,name\n1,first\n")
    adapter: BaseAdapter = resolve_adapter(adapter_name="duckdb")
    connection: Any = adapter.connect({"database": str(tmp_path / "warehouse.duckdb")})
    seen: list[tuple[int, dict[str, str | int]]] = []
    execute: Any = ObservedConnection.execute

    def recording_execute(self: ObservedConnection, sql: str, *args: Any, **kwargs: Any) -> Any:
        seen.append((threading.get_ident(), statement_tags()))
        return execute(self, sql, *args, **kwargs)

    monkeypatch.setattr(ObservedConnection, "execute", recording_execute)
    with (
        invocation_scope("i-1"),
        invocation_tags_scope(command="build", target="dev"),
    ):
        report: str = run_sqlload_project(
            project=_PROJECT.format(root=(tmp_path / "landing").as_posix()),
            sessions=load_sessions(
                session="warehouse",
                adapter=adapter,
                connection_config={},
                base_connection=connection,
                database=None,
                loads=SOURCE_LOADS,
            ),
            plan=([], [], False),
        )

    assert '"error":null' in report.replace(" ", ""), report
    assert {thread for thread, _ in seen} - {threading.get_ident()}
    assert all(tags == test_case.expected_tags for _, tags in seen)


@pytest.mark.parametrize(
    "test_case",
    [
        InPlaceLoadTestCase(
            description="an existing stage over the files: the plan shows the in-place route and "
            "Snowflake COPYs them from the stage, with nothing put",
            connection_config={"load_method": _EXISTING_STAGE},
            loads=SOURCE_LOADS,
            expected_plan=(
                "route  Snowflake COPYs directly from s3://lake-bucket/src/ "
                "(nothing through the loader)",
            ),
            expected_sent=(_FROM_STAGE,),
            expected_unsent=(_PUT,),
            expected_error="",
        ),
        InPlaceLoadTestCase(
            description="no load_method: the user stage reaches no file in S3, so the plan "
            "refuses the table with the fix, as SQLLoad's own connection does",
            connection_config={},
            loads=SOURCE_LOADS,
            expected_plan=("no external stage covers it",),
            expected_sent=(),
            expected_unsent=(_FROM_STAGE, _PUT),
            expected_error="no external stage covers it",
        ),
        InPlaceLoadTestCase(
            description="no load_method, and the source copies to the internal stage: SQLLoad "
            "downloads the files unchanged and PUTs them to the user stage",
            connection_config={},
            loads=SOURCE_LOADS,
            expected_plan=("uploaded unchanged to @~",),
            expected_sent=(_PUT, "@~/"),
            expected_unsent=(_FROM_STAGE,),
            expected_error="",
            source_settings="copy_to_internal_stage = true\n",
        ),
        InPlaceLoadTestCase(
            description="a stage SQLLoad would create: its storage integration is checked through "
            "the session, as through SQLLoad's own connection, and one that does not exist "
            "refuses the table",
            connection_config={
                "load_method": {
                    "type": "external_stage",
                    "url": "s3://lake-bucket/",
                    "storage_integration": "LAKE_INT",
                    "region": "us-east-1",
                    "endpoint": "ENDPOINT",
                }
            },
            loads=SOURCE_LOADS,
            expected_plan=("storage integration LAKE_INT does not exist",),
            expected_sent=("SHOW INTEGRATIONS LIKE 'LAKE_INT'",),
            expected_unsent=(_FROM_STAGE, _PUT),
            expected_error="storage integration LAKE_INT does not exist",
        ),
        InPlaceLoadTestCase(
            description="a loader's session takes the load_method too, as SQLLoad stages a Python "
            "table's rows by it: the same stage route, with nothing put",
            connection_config={"load_method": _EXISTING_STAGE},
            loads=PYTHON_TABLE_LOADS,
            expected_plan=(
                "route  Snowflake COPYs directly from s3://lake-bucket/src/ "
                "(nothing through the loader)",
            ),
            expected_sent=(_FROM_STAGE,),
            expected_unsent=(_PUT,),
            expected_error="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_snowflake_connection_with_a_load_method_when_loading_files_then_they_take_its_route(
    test_case: InPlaceLoadTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("AWS_ACCESS_KEY_ID", "test")
    monkeypatch.setenv("AWS_SECRET_ACCESS_KEY", "test")
    adapter: RecordingSnowflake = RecordingSnowflake()
    with stub_bucket(
        "lake-bucket", {"src/1.csv": "id,amount\n1,10\n2,20\n", "src/2.csv": "id,amount\n3,30\n"}
    ) as endpoint:
        sessions: dict[str, dict[str, object]] = load_sessions(
            session="warehouse",
            adapter=cast(BaseAdapter, adapter),
            connection_config=json.loads(
                json.dumps(test_case.connection_config).replace("ENDPOINT", endpoint)
            ),
            base_connection=None,
            database="DB",
            loads=test_case.loads,
        )
        project: str = _LAKE_PROJECT.format(endpoint=endpoint) + test_case.source_settings
        lines: list[str] = []
        report: dict[str, Any] = {"tables": []}
        error: str = ""
        try:
            lines = json.loads(
                plan_sqlload_project(project=project, sessions=sessions, plan=([], [], False))
            )["lines"]
            report = json.loads(
                run_sqlload_project(project=project, sessions=sessions, plan=([], [], False))
            )
        except RuntimeError as failure:
            error = str(failure)

    plan: str = "\n".join(lines)
    sent: str = re.sub(r"(?m)^.*/sqlload/probe/.*$", "", "\n".join(adapter.sent))
    error = "\n".join(filter(None, [error, *(table["error"] for table in report["tables"])]))
    assert all(text in plan for text in test_case.expected_plan), plan
    assert all(text in sent for text in test_case.expected_sent), sent
    assert not any(text in sent for text in test_case.expected_unsent), sent
    assert (test_case.expected_error in error, bool(error)) == (
        True,
        bool(test_case.expected_error),
    ), error


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksSinkSessionTestCase(
            description="no volume: a sink only reads its model through the session",
            connection_config={},
            expected_plan="orders",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_databricks_connection_when_planning_a_sink_then_its_session_needs_no_volume(
    test_case: DatabricksSinkSessionTestCase, tmp_path: Path
) -> None:
    adapter: RecordingDatabricks = RecordingDatabricks()

    plan: str = "\n".join(
        json.loads(
            plan_sqlload_project(
                project=_SESSION_SINK_PROJECT.format(root=tmp_path.as_posix()),
                sessions=load_sessions(
                    session="warehouse",
                    adapter=cast(BaseAdapter, adapter),
                    connection_config=test_case.connection_config,
                    base_connection=None,
                    database="CAT",
                    loads=SOURCE_LOADS,
                    stages=False,
                ),
                plan=([], [], False),
            )
        )["lines"]
    )

    assert test_case.expected_plan in plan, plan


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksVolumeTestCase(
            description="a volume: files stage in it, for a loader's session too",
            connection_config={"volume": "CAT.RAW.STAGE"},
            loads=PYTHON_TABLE_LOADS,
            expected_plan="into Databricks dev",
            expected_error="",
        ),
        DatabricksVolumeTestCase(
            description="no volume: the load is refused with the reason",
            connection_config={},
            loads=SOURCE_LOADS,
            expected_plan="",
            expected_error="Set `volume` on the Databricks connection, such as",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_databricks_connection_when_planning_a_load_then_its_volume_stages_the_files(
    test_case: DatabricksVolumeTestCase, tmp_path: Path
) -> None:
    landing: Path = tmp_path / "orders"
    landing.mkdir()
    (landing / "1.csv").write_text("id,name\n1,first\n")
    (landing / "2.csv").write_text("id,name\n2,second\n")
    adapter: RecordingDatabricks = RecordingDatabricks()

    plan: str = ""
    error: str = ""
    try:
        plan = "\n".join(
            json.loads(
                plan_sqlload_project(
                    project=_PROJECT_HEAD.format(root=tmp_path.as_posix())
                    + _APPEND_SOURCE.format(name="orders"),
                    sessions=load_sessions(
                        session="warehouse",
                        adapter=cast(BaseAdapter, adapter),
                        connection_config=test_case.connection_config,
                        base_connection=None,
                        database="CAT",
                        loads=test_case.loads,
                    ),
                    plan=([], [], False),
                )
            )["lines"]
        )
    except (RuntimeError, LoadSessionError) as failure:
        error = str(failure)

    assert (test_case.expected_plan in plan, test_case.expected_error in error) == (True, True), (
        plan or error
    )
    assert bool(error) is bool(test_case.expected_error), error
    assert all(
        tempfile.gettempdir() in cast(list[str], config["staging_allowed_local_path"])
        for config in adapter.connected
    )
