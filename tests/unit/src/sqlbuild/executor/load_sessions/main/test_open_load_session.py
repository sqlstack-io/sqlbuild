from __future__ import annotations

import threading
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import resolve_adapter, run_sqlload_project
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.observed_connection import ObservedConnection
from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.observability import invocation_scope
from sqlbuild.runtime.observability.query_tags.main.invocation_tags_scope import (
    invocation_tags_scope,
)
from sqlbuild.runtime.observability.query_tags.main.statement_tags import statement_tags
from tests.unit.src.sqlbuild.executor.load_sessions.main._test_types import (
    CommittedRowsTestCase,
    LoadSessionTagsTestCase,
    SessionLoadTestCase,
    UnsupportedAdapterTestCase,
)
from tests.unit.src.sqlbuild.executor.load_sessions.main.helpers import (
    committed_totals,
    load_errors,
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
_APPEND_SOURCE: str = """
[sources.{name}]
kind = "files"
connection = "landing"
path = "{name}/"
format = "csv"
write_strategy = "append"
"""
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
            ),
            plan=([], [], False),
        )

    assert '"error":null' in report.replace(" ", ""), report
    assert {thread for thread, _ in seen} - {threading.get_ident()}
    assert all(tags == test_case.expected_tags for _, tags in seen)
