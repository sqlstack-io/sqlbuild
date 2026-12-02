"""Incrementals keep their rows across builds when models also build into an attached database."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    AttachedDatabaseIncrementalTestCase,
    FirstBuildOverExistingTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    execute_duckdb_sql,
    hide_relation_from_planning,
    query_attached_rows,
    run_build,
    write_attached_database_project,
)

_APPEND_INCREMENTAL: str = (
    'MODEL (materialized incremental, incremental_strategy append, description "inc");\n'
    "SELECT @@n AS id\n"
)
_ATTACHED_INCREMENTAL: str = (
    "MODEL (materialized incremental, incremental_strategy append, database other, "
    'description "inc");\n'
    "SELECT @@n AS id\n"
)
_SOURCE_INCREMENTAL: str = (
    'MODEL (materialized incremental, incremental_strategy append, description "inc");\n'
    'SELECT @@n AS id FROM __source("raw_orders") LIMIT 1\n'
)
_FRESHNESS_SOURCE: str = (
    "sources:\n  - name: raw_orders\n    description: Orders\n    schema: raw\n    table: orders\n"
    "    columns:\n      - name: id\n        type: integer\n"
    "      - name: updated_at\n        type: timestamp\n"
    "    freshness:\n      column: updated_at\n"
)
_ATTACHED_TABLE: str = (
    'MODEL (materialized table, database other, description "t");\nSELECT 1 AS id\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        AttachedDatabaseIncrementalTestCase(
            description="incremental in the target database beside a table in the attached one",
            model_files=(("inc", _APPEND_INCREMENTAL), ("elsewhere", _ATTACHED_TABLE)),
            expected_relation="orders.dev.inc",
            expected_rows=((1,), (2,)),
        ),
        AttachedDatabaseIncrementalTestCase(
            description="incremental in the attached database beside a table in the target one",
            model_files=(
                ("inc", _ATTACHED_INCREMENTAL),
                ("local", 'MODEL (materialized table, description "t");\nSELECT 1 AS id\n'),
            ),
            expected_relation="other.dev.inc",
            expected_rows=((1,), (2,)),
        ),
        AttachedDatabaseIncrementalTestCase(
            description="a same-named table in the attached database is not the incremental's",
            model_files=(("inc", _APPEND_INCREMENTAL), ("elsewhere", _ATTACHED_TABLE)),
            expected_relation="orders.dev.inc",
            expected_rows=((1,), (2,)),
            attached_setup_sql="CREATE SCHEMA dev; CREATE TABLE dev.inc AS SELECT 99 AS id",
        ),
        AttachedDatabaseIncrementalTestCase(
            description="source freshness records in the target database beside an attached model",
            model_files=(("inc", _SOURCE_INCREMENTAL), ("elsewhere", _ATTACHED_TABLE)),
            expected_relation="orders.dev.inc",
            expected_rows=((1,), (2,)),
            target_setup_sql=(
                "CREATE SCHEMA raw; CREATE TABLE raw.orders AS "
                "SELECT 1 AS id, TIMESTAMP '2026-01-01' AS updated_at"
            ),
            source_files=(("raw", _FRESHNESS_SOURCE),),
        ),
        AttachedDatabaseIncrementalTestCase(
            description="incremental alone in the target database",
            model_files=(("inc", _APPEND_INCREMENTAL),),
            expected_relation="orders.dev.inc",
            expected_rows=((1,), (2,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_models_in_attached_database_when_building_twice_then_incremental_keeps_rows(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    test_case: AttachedDatabaseIncrementalTestCase,
) -> None:
    db_path: Path = write_attached_database_project(
        project_dir=tmp_path,
        model_files=test_case.model_files,
        source_files=test_case.source_files,
    )
    execute_duckdb_sql(db_path=db_path, sql=test_case.target_setup_sql)
    execute_duckdb_sql(db_path=tmp_path / "other.duckdb", sql=test_case.attached_setup_sql)

    first: tuple[int, str] = run_build(
        project_dir=tmp_path, flags=("--vars", '{"n": 1}'), capsys=capsys
    )
    second: tuple[int, str] = run_build(
        project_dir=tmp_path, flags=("--vars", '{"n": 2}'), capsys=capsys
    )

    assert (first[0], second[0]) == (0, 0), first[1] + second[1]
    assert (
        query_attached_rows(
            db_path=db_path, sql=f"SELECT id FROM {test_case.expected_relation} ORDER BY id"
        )
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        FirstBuildOverExistingTestCase(
            description="a plan that misses the existing table fails instead of replacing it",
            hidden_relation="inc",
            expected_exit_code=1,
            expected_fragments=(
                "[B006]",
                "incremental model 'inc' was planned as a first build, but",
                "already exists",
            ),
            expected_rows=((1,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_existing_incremental_planned_as_new_when_building_then_fails_and_keeps_rows(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: FirstBuildOverExistingTestCase,
) -> None:
    db_path: Path = write_attached_database_project(
        project_dir=tmp_path,
        model_files=(("inc", _APPEND_INCREMENTAL), ("elsewhere", _ATTACHED_TABLE)),
    )
    first: tuple[int, str] = run_build(
        project_dir=tmp_path, flags=("--vars", '{"n": 1}'), capsys=capsys
    )
    assert first[0] == 0, first[1]
    hide_relation_from_planning(monkeypatch=monkeypatch, name=test_case.hidden_relation)

    exit_code: int
    output: str
    exit_code, output = run_build(project_dir=tmp_path, flags=("--vars", '{"n": 2}'), capsys=capsys)

    assert exit_code == test_case.expected_exit_code, output
    assert [fragment in output for fragment in test_case.expected_fragments] == [
        True for _ in test_case.expected_fragments
    ], output
    assert (
        query_attached_rows(db_path=db_path, sql="SELECT id FROM orders.dev.inc ORDER BY id")
        == test_case.expected_rows
    )
