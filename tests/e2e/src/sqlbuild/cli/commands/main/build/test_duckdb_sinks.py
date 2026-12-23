"""E2E coverage for a DuckDB model's sink delivering into a DuckDB file through SQLLoad."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DuckDbCheckedSinkE2ETestCase,
    DuckDbEmptySinkE2ETestCase,
    DuckDbExportedSinkE2ETestCase,
    DuckDbOwnFileSinkE2ETestCase,
    DuckDbSinkCollisionE2ETestCase,
    DuckDbSinkE2ETestCase,
    DuckDbWidenedSinkE2ETestCase,
    DuckDbWindowedSinkPlanE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    query_duckdb,
    run_sqb,
    sink_delivery_project,
)

_ORDERS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders{entry})),\n);\n\n"
    "SELECT 1 AS order_id UNION ALL SELECT 2 AS order_id\n"
)
_ARCHIVE: str = "archive.duckdb"
_BUILD_FILE: str = "shop.duckdb"
_DELIVERED: str = "orders.serving OK"
_BUILD: tuple[str, ...] = ("build",)
_FULL_REFRESH: tuple[str, ...] = ("build", "--full-refresh")
_ONCE: tuple[tuple[object, ...], ...] = ((1,), (2,))
_EXPORTED: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders{entry})),\n);\n\n"
    "SELECT 1 AS order_id UNION ALL SELECT 7 AS order_id\n"
)
_EMPTY: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy replace{entry})),\n);\n\n"
    "SELECT 1 AS order_id WHERE false\n"
)
_TWICE: tuple[tuple[object, ...], ...] = ((1,), (1,), (2,), (2,))
_TWO_SINKS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table DailyOrders, write_strategy replace),\n"
    "    (to backup, table dailyorders, write_strategy replace)),\n);\n\n"
    "SELECT 1 AS order_id\n"
)
_BACKUP_SINK: str = (
    'loader_schema = "serving"\n\n[targets.prod.sinks.backup]\nconnection = "serving"\n'
    'loader_schema = "serving"\n'
)
_CHECKED: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy replace,\n"
    '    checks (unique [order_id], max_row_drop "20%"))),\n);\n\n'
    "SELECT unnest([{rows}]) AS order_id\n"
)
_FIVE: tuple[tuple[object, ...], ...] = ((1,), (2,), (3,), (4,), (5,))
_ENDS_EARLIER: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy delete_insert,\n"
    "    cursor_column order_id{entry})),\n);\n\n"
    "SELECT 1 AS order_id UNION ALL SELECT 2 AS order_id\n"
)
# A model holding orders 1 to 6, delivered to a cursor delete_insert sink.
_SIX: str = _ENDS_EARLIER.replace(
    "SELECT 1 AS order_id UNION ALL SELECT 2 AS order_id",
    "SELECT unnest([1, 2, 3, 4, 5, 6]) AS order_id",
)
# Replaces the build's sink run with one raising a RuntimeError that has no message.
_SINK_RAISES: str = """
import sqlbuild.executor.build._helpers.load_node as load_node


def _raised(**arguments):
    raise RuntimeError()


load_node.run_sink = _raised
"""
_HELD: str = (
    "CREATE SCHEMA serving; CREATE TABLE serving.orders (order_id INTEGER); "
    "INSERT INTO serving.orders VALUES (1), (5), (9)"
)
_WIDER: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy append{entry})),\n);\n\n"
    "SELECT CAST(3000000000 AS DECIMAL(38, 0)) AS order_id\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbWindowedSinkPlanE2ETestCase(
            description="a cursor delete_insert sink takes the window, and the plan names it",
            sink_entry=", write_strategy delete_insert, cursor_column order_id",
            expected_fragment="orders sink serving · window from 2 through 4 ",
            unexpected_fragment="no selected node uses a cursor",
        ),
        DuckDbWindowedSinkPlanE2ETestCase(
            description="a cursor merge sink takes no window, and the plan names none",
            sink_entry=", write_strategy merge, unique_key [order_id], cursor_column order_id",
            expected_fragment="orders sink serving ",
            unexpected_fragment="window from",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_window_when_planning_a_sink_then_the_plan_names_the_window_it_covers(
    tmp_path: Path, test_case: DuckDbWindowedSinkPlanE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "plan",
            "--select",
            "+sink:orders.serving",
            "--start-cursor",
            "2",
            "--end-cursor",
            "4",
        ),
        project_dir=project_dir,
    )
    output: str = " ".join((run.stdout + run.stderr).split())

    assert run.returncode == 0, output
    assert test_case.expected_fragment in output, output
    assert test_case.unexpected_fragment not in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbSinkE2ETestCase(
            description="two builds append the model's rows to another DuckDB file twice",
            destination=_ARCHIVE,
            sink_entry=", write_strategy append",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_TWICE,
        ),
        DuckDbSinkE2ETestCase(
            description="two builds replacing the table leave the model's rows once",
            destination=_ARCHIVE,
            sink_entry=", write_strategy replace",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_ONCE,
        ),
        DuckDbSinkE2ETestCase(
            description="two builds merging on the key leave the model's rows once",
            destination=_ARCHIVE,
            sink_entry=", write_strategy merge, unique_key [order_id]",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_ONCE,
        ),
        DuckDbSinkE2ETestCase(
            description="two builds replacing each key's rows leave the model's rows once",
            destination=_ARCHIVE,
            sink_entry=", write_strategy delete_insert, replace_key [order_id]",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_ONCE,
        ),
        DuckDbSinkE2ETestCase(
            description="a full refresh reloads an appending DuckDB sink",
            destination=_ARCHIVE,
            sink_entry=", write_strategy append",
            builds=(_BUILD, _FULL_REFRESH),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_ONCE,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_duckdb_sink_when_building_then_sqlload_delivers_into_the_file(
    tmp_path: Path, test_case: DuckDbSinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": test_case.destination},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    runs: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *argv), project_dir=project_dir) for argv in test_case.builds
    ]
    output: str = " ".join((runs[-1].stdout + runs[-1].stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / test_case.destination,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert tuple(run.returncode for run in runs) == test_case.expected_exit_codes, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbWidenedSinkE2ETestCase(
            description="a sink never widens a column by default, and the table keeps its type",
            project_settings="",
            sink_entry="",
            expected_exit_code=1,
            expected_fragment="or set auto_widen = true",
            expected_type="BIGINT",
            expected_rows=((7,),),
        ),
        DuckDbWidenedSinkE2ETestCase(
            description="the project's auto_widen lets a sink widen the column it infers",
            project_settings="auto_widen = true\n",
            sink_entry="",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_type="DECIMAL(38,0)",
            expected_rows=((7,), (3000000000,)),
        ),
        DuckDbWidenedSinkE2ETestCase(
            description="a sink entry's own auto_widen false wins over the project's",
            project_settings="auto_widen = true\n",
            sink_entry=", auto_widen false",
            expected_exit_code=1,
            expected_fragment="or set auto_widen = true",
            expected_type="BIGINT",
            expected_rows=((7,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_wider_model_column_when_its_sink_appends_then_only_auto_widen_widens_the_table(
    tmp_path: Path, test_case: DuckDbWidenedSinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_WIDER.format(entry=test_case.sink_entry),
    )
    project_file: Path = project_dir / "sqlbuild_project.toml"
    project_file.write_text(
        project_file.read_text(encoding="utf-8") + f"\n[settings]\n{test_case.project_settings}",
        encoding="utf-8",
    )
    execute_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql=(
            "CREATE SCHEMA serving; CREATE TABLE serving.orders (order_id BIGINT); "
            "INSERT INTO serving.orders VALUES (7)"
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    column_type: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT data_type FROM information_schema.columns "
        "WHERE table_schema = 'serving' AND table_name = 'orders' AND column_name = 'order_id'",
    )
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(column_type) == ((test_case.expected_type,),), output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbOwnFileSinkE2ETestCase(
            description="a sink into the build's own file is refused, and every model still builds",
            write_strategy="replace",
            expected_fragment=(
                f"{_BUILD_FILE}, the DuckDB file the build writes, where a sink could replace the "
                "build's own tables"
            ),
            expected_tables=(("prod", "customers"), ("prod", "orders")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_into_the_builds_own_file_when_building_then_it_is_refused_and_models_stay(
    tmp_path: Path, test_case: DuckDbOwnFileSinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _BUILD_FILE},
        sink_keys='loader_schema = "prod"\n',
        model_sql=_ORDERS.format(entry=f", write_strategy {test_case.write_strategy}").replace(
            "table orders", "table customers"
        ),
    )
    (project_dir / "sql/models/customers.sql").write_text(
        "MODEL (description 'One row per customer', materialized table);\n\n"
        "SELECT 10 AS customer_id UNION ALL SELECT 20 AS customer_id\n",
        encoding="utf-8",
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    tables: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _BUILD_FILE,
        sql="SELECT table_schema, table_name FROM information_schema.tables "
        "WHERE table_schema IN ('prod', 'serving') AND NOT starts_with(table_name, '_sqlbuild') "
        "ORDER BY 1, 2",
    )
    customers: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _BUILD_FILE,
        sql="SELECT customer_id FROM prod.customers ORDER BY customer_id",
    )

    assert run.returncode == 1, output
    assert test_case.expected_fragment in output, output
    assert tuple(tables) == test_case.expected_tables, output
    assert tuple(customers) == ((10,), (20,)), output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbExportedSinkE2ETestCase(
            description="an append adds the model's rows beside the exporter's",
            sink_entry=", write_strategy append",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (7,), (7,)),
        ),
        DuckDbExportedSinkE2ETestCase(
            description="a merge updates key 7 in place and adds key 1",
            sink_entry=", write_strategy merge, unique_key [order_id]",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (7,)),
        ),
        DuckDbExportedSinkE2ETestCase(
            description="a keyed delete_insert replaces key 7's rows and adds key 1",
            sink_entry=", write_strategy delete_insert, replace_key [order_id]",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (7,)),
        ),
        DuckDbExportedSinkE2ETestCase(
            description="with full_refresh false, a full refresh appends as a build does",
            sink_entry=", write_strategy append, full_refresh false",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (7,), (7,)),
            command=_FULL_REFRESH,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exporter_made_duckdb_table_when_a_sink_delivers_then_it_keeps_the_exporters_columns(
    tmp_path: Path, test_case: DuckDbExportedSinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_EXPORTED.format(entry=test_case.sink_entry),
    )
    execute_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql=(
            "CREATE SCHEMA serving; "
            "CREATE TABLE serving.orders (order_id INTEGER, note VARCHAR DEFAULT 'exported'); "
            "INSERT INTO serving.orders (order_id) VALUES (7)"
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )
    columns: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT column_name FROM information_schema.columns "
        "WHERE table_schema = 'serving' AND table_name = 'orders' ORDER BY ordinal_position",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output
    assert ("note",) in columns, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbEmptySinkE2ETestCase(
            description="an empty model doesn't wipe the table",
            sink_entry="",
            expected_exit_code=1,
            expected_fragment="Set allow_empty = true on the table if an empty result is real",
            expected_rows=((7,),),
        ),
        DuckDbEmptySinkE2ETestCase(
            description="allow_empty lets an empty model empty the table",
            sink_entry=", allow_empty true",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_empty_model_when_its_sink_replaces_a_table_with_rows_then_only_allow_empty_empties_it(
    tmp_path: Path, test_case: DuckDbEmptySinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_EMPTY.format(entry=test_case.sink_entry),
    )
    execute_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql=(
            "CREATE SCHEMA serving; CREATE TABLE serving.orders (order_id INTEGER); "
            "INSERT INTO serving.orders VALUES (7)"
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbCheckedSinkE2ETestCase(
            description="a repeated key fails the unique check and keeps the table",
            model_rows="1, 2, 3, 4, 4",
            expected_exit_code=1,
            expected_fragment="checks.unique failed: 1 value of (order_id) appears in more than one row",
            expected_rows=_FIVE,
        ),
        DuckDbCheckedSinkE2ETestCase(
            description="losing two of five rows fails max_row_drop and keeps the table",
            model_rows="1, 2, 3",
            expected_exit_code=1,
            expected_fragment="checks.max_row_drop failed: the table would go from 5 to 3 rows",
            expected_rows=_FIVE,
        ),
        DuckDbCheckedSinkE2ETestCase(
            description="losing one of five rows passes both checks and replaces the table",
            model_rows="1, 2, 3, 4",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,), (3,), (4,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_with_checks_when_building_then_only_a_delivery_within_them_replaces_the_table(
    tmp_path: Path, test_case: DuckDbCheckedSinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_CHECKED.format(rows=test_case.model_rows),
    )
    execute_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql=(
            "CREATE SCHEMA serving; CREATE TABLE serving.orders (order_id INTEGER); "
            "INSERT INTO serving.orders VALUES (1), (2), (3), (4), (5)"
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbSinkCollisionE2ETestCase(
            description="sinks resolving to one existing table are both refused before delivering",
            existing=(
                "CREATE SCHEMA serving; CREATE TABLE serving.DailyOrders (order_id INTEGER); "
                "INSERT INTO serving.DailyOrders VALUES (7)"
            ),
            expected_exit_code=1,
            expected_fragment="two sinks never write one destination; neither delivers",
            expected_tables=(("DailyOrders", 7),),
        ),
        DuckDbSinkCollisionE2ETestCase(
            description=(
                "without that table, DailyOrders would still load into the dailyorders table "
                "the other sink creates, so both are refused"
            ),
            existing="CREATE SCHEMA serving",
            expected_exit_code=1,
            expected_fragment=(
                "sink 'orders.serving' (table DailyOrders) plans serving.daily_orders and sink "
                "'orders.backup' (table dailyorders) plans serving.dailyorders on one connection"
            ),
            expected_tables=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_sinks_compile_accepts_when_their_connection_resolves_them_then_one_table_refuses_both(
    tmp_path: Path, test_case: DuckDbSinkCollisionE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys=_BACKUP_SINK,
        model_sql=_TWO_SINKS,
    )
    execute_duckdb(db_path=project_dir / _ARCHIVE, sql=test_case.existing)

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    names: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT table_name FROM duckdb_tables() WHERE schema_name = 'serving' ORDER BY 1",
    )
    tables: list[tuple[object, ...]] = [
        (
            name,
            *query_duckdb(
                db_path=project_dir / _ARCHIVE, sql=f'SELECT order_id FROM serving."{name}"'
            )[0],
        )
        for (name,) in names
    ]

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(tables) == test_case.expected_tables, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbEmptySinkE2ETestCase(
            description="a model ending before the sink's table fails, naming both, and the table keeps its rows",
            sink_entry="",
            expected_exit_code=1,
            expected_fragment="the source ends at order_id 2, but the table holds rows up to 9",
            expected_rows=((1,), (5,), (9,)),
        ),
        DuckDbEmptySinkE2ETestCase(
            description="allow_empty trims the table to the model's newest value and replaces it",
            sink_entry=", allow_empty true",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_ending_before_its_cursor_sink_when_building_then_only_allow_empty_trims_the_table(
    tmp_path: Path, test_case: DuckDbEmptySinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_ENDS_EARLIER.format(entry=test_case.sink_entry),
    )
    execute_duckdb(db_path=project_dir / _ARCHIVE, sql=_HELD)

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbEmptySinkE2ETestCase(
            description="a window replaces only the table's rows inside it and keeps the rest",
            sink_entry="",
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,), (3,), (4,), (5,), (9,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_window_when_building_a_cursor_sink_then_it_replaces_only_the_window(
    tmp_path: Path, test_case: DuckDbEmptySinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_SIX.format(entry=test_case.sink_entry),
    )
    execute_duckdb(db_path=project_dir / _ARCHIVE, sql=_HELD)

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--start-cursor", "2", "--end-cursor", "4"),
        project_dir=project_dir,
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / _ARCHIVE,
        sql="SELECT order_id FROM serving.orders ORDER BY order_id",
    )

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbEmptySinkE2ETestCase(
            description="a sink run raising a bare RuntimeError fails naming it, not as delivered",
            sink_entry=", write_strategy append",
            expected_exit_code=1,
            expected_fragment="RuntimeError raised without a message",
            expected_rows=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_that_raises_without_a_message_when_building_then_it_fails_naming_it(
    tmp_path: Path, test_case: DuckDbEmptySinkE2ETestCase
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "duckdb", "database": _ARCHIVE},
        sink_keys='loader_schema = "serving"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )
    extlib: Path = tmp_path / "extlib"
    extlib.mkdir()
    _ = (extlib / "sitecustomize.py").write_text(_SINK_RAISES, encoding="utf-8")

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
        env={
            "PYTHONPATH": os.pathsep.join(
                filter(None, (str(extlib), os.environ.get("PYTHONPATH")))
            ),
            "PYTHONDONTWRITEBYTECODE": "1",
        },
    )
    output: str = " ".join((run.stdout + run.stderr).split())

    assert run.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    assert _DELIVERED not in output, output
