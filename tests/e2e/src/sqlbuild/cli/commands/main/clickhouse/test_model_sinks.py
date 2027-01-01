"""E2E coverage for a DuckDB model's sink delivering into ClickHouse through SQLLoad."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseDroppedColumnSinkE2ETestCase,
    ClickHouseExportedSinkE2ETestCase,
    ClickHouseSinkChangesPlanE2ETestCase,
    ClickHouseSinkE2ETestCase,
    ClickHouseTimesSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb, sink_delivery_project

_ORDERS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy {strategy})),\n);\n\n"
    "SELECT {value} AS order_id\n"
)

_TIMES: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy replace{entry_keys})),\n);\n\n"
    "SELECT 1 AS order_id, DATE '2026-01-01' AS day, TIMESTAMP '{seen_at}' AS seen_at\n"
)

_EXPORTED_TIMES: tuple[tuple[object, ...], ...] = (("7", "2020-01-01", "2020-01-01 00:00:00.000"),)

_NOTES: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy replace)),\n);\n\n"
    "SELECT 1 AS order_id{note}\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseSinkE2ETestCase(
            description="a build delivers the model's rows into ClickHouse",
            model_values=(1,),
            builds=(("build",),),
            expected_exit_codes=(0,),
            expected_rows=((1,),),
        ),
        ClickHouseSinkE2ETestCase(
            description="a full refresh reloads the destination with the rebuilt rows",
            model_values=(1, 2),
            builds=(("build",), ("build", "--full-refresh")),
            expected_exit_codes=(0, 0),
            expected_rows=((2,),),
            write_strategy="append",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clickhouse_sink_when_building_then_sqlload_delivers_the_model_rows(
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
    sink_database: str,
    test_case: ClickHouseSinkE2ETestCase,
) -> None:
    runs: list[subprocess.CompletedProcess[str]] = [
        run_sqb(
            command=("--no-color", *argv),
            project_dir=sink_delivery_project(
                tmp_path=tmp_path,
                destination={"kind": "clickhouse", **clickhouse_e2e_config},
                sink_keys=f'loader_schema = "{sink_database}"\n',
                model_sql=_ORDERS.format(value=value, strategy=test_case.write_strategy),
            ),
        )
        for value, argv in zip(test_case.model_values, test_case.builds, strict=True)
    ]
    rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
        config=clickhouse_e2e_config,
        sql=f"SELECT order_id FROM {sink_database}.orders ORDER BY order_id",
    )

    assert tuple(run.returncode for run in runs) == test_case.expected_exit_codes, [
        run.stdout + run.stderr for run in runs
    ]
    assert rows == test_case.expected_rows, [run.stdout for run in runs]


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseExportedSinkE2ETestCase(
            description="an append adds the model's rows beside the exporter's",
            write_strategy="append",
            expected_rows=((1,), (7,)),
        ),
        ClickHouseExportedSinkE2ETestCase(
            description="a merge keeps key 7 and adds key 1",
            write_strategy="merge, unique_key [order_id]",
            expected_rows=((1,), (7,)),
        ),
        ClickHouseExportedSinkE2ETestCase(
            description="a keyed delete_insert keeps key 7 and adds key 1",
            write_strategy="delete_insert, replace_key [order_id]",
            expected_rows=((1,), (7,)),
        ),
        ClickHouseExportedSinkE2ETestCase(
            description="a replace leaves only the model's rows",
            write_strategy="replace",
            expected_rows=((1,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exporter_made_clickhouse_table_when_a_sink_delivers_then_it_loads(
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
    sink_database: str,
    test_case: ClickHouseExportedSinkE2ETestCase,
) -> None:
    execute_clickhouse_sql(
        config=clickhouse_e2e_config,
        statements=(
            f"CREATE TABLE {sink_database}.orders (order_id Int64, note String DEFAULT 'exported') "
            "ENGINE = MergeTree ORDER BY order_id",
            f"INSERT INTO {sink_database}.orders (order_id) VALUES (7)",
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=sink_delivery_project(
            tmp_path=tmp_path,
            destination={"kind": "clickhouse", **clickhouse_e2e_config},
            sink_keys=f'loader_schema = "{sink_database}"\n',
            model_sql=_ORDERS.format(value=1, strategy=test_case.write_strategy),
        ),
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
        config=clickhouse_e2e_config,
        sql=f"SELECT order_id FROM {sink_database}.orders ORDER BY order_id",
    )

    assert run.returncode == 0, output
    assert "orders.serving OK" in output, output
    assert rows == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseTimesSinkE2ETestCase(
            description="a date and millisecond timestamp load into the exporter's columns",
            seen_at="2026-01-01 10:00:00.123",
            expected_exit_code=0,
            expected_rows=(("1", "2026-01-01", "2026-01-01 10:00:00.123"),),
        ),
        ClickHouseTimesSinkE2ETestCase(
            description="a timestamp finer than a millisecond fails and leaves the table",
            seen_at="2026-01-01 10:00:00.123456",
            expected_exit_code=1,
            expected_rows=_EXPORTED_TIMES,
            expected_fragment="can't hold 2026-01-01 10:00:00.123456",
        ),
        ClickHouseTimesSinkE2ETestCase(
            description="the sink entry's on_sub_millisecond truncate cuts the finer digits",
            seen_at="2026-01-01 10:00:00.123456",
            expected_exit_code=0,
            expected_rows=(("1", "2026-01-01", "2026-01-01 10:00:00.123"),),
            entry_keys=", on_sub_millisecond 'truncate'",
        ),
        ClickHouseTimesSinkE2ETestCase(
            description="the project's on_sub_millisecond truncate cuts them for every sink",
            seen_at="2026-01-01 10:00:00.123456",
            expected_exit_code=0,
            expected_rows=(("1", "2026-01-01", "2026-01-01 10:00:00.123"),),
            project_settings='on_sub_millisecond = "truncate"\n',
        ),
        ClickHouseTimesSinkE2ETestCase(
            description="the sink entry's on_sub_millisecond fail wins over the project's",
            seen_at="2026-01-01 10:00:00.123456",
            expected_exit_code=1,
            expected_rows=_EXPORTED_TIMES,
            entry_keys=", on_sub_millisecond 'fail'",
            project_settings='on_sub_millisecond = "truncate"\n',
            expected_fragment="can't hold 2026-01-01 10:00:00.123456",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exporter_made_clickhouse_table_with_date_and_millisecond_columns_when_a_sink_replaces_it_then_it_keeps_them(
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
    sink_database: str,
    test_case: ClickHouseTimesSinkE2ETestCase,
) -> None:
    execute_clickhouse_sql(
        config=clickhouse_e2e_config,
        statements=(
            f"CREATE TABLE {sink_database}.orders (order_id Int64, day Date, seen_at DateTime64(3)) "
            "ENGINE = MergeTree PARTITION BY toYYYYMM(day) ORDER BY (day, order_id)",
            f"INSERT INTO {sink_database}.orders VALUES (7, '2020-01-01', '2020-01-01 00:00:00.000')",
        ),
    )

    run: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=sink_delivery_project(
            tmp_path=tmp_path,
            destination={"kind": "clickhouse", **clickhouse_e2e_config},
            sink_keys=(
                f'loader_schema = "{sink_database}"\n\n[settings]\n{test_case.project_settings}'
            ),
            model_sql=_TIMES.format(entry_keys=test_case.entry_keys, seen_at=test_case.seen_at),
        ),
    )
    output: str = " ".join((run.stdout + run.stderr).split())
    rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
        config=clickhouse_e2e_config,
        sql=(
            "SELECT toString(order_id), toString(day), toString(seen_at) "
            f"FROM {sink_database}.orders ORDER BY order_id"
        ),
    )
    types: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
        config=clickhouse_e2e_config,
        sql=(
            f"SELECT name, type FROM system.columns WHERE database = '{sink_database}' "
            "AND table = 'orders' AND NOT startsWith(name, '_sqlload_') ORDER BY position"
        ),
    )

    assert (run.returncode, rows, types) == (
        test_case.expected_exit_code,
        test_case.expected_rows,
        (("order_id", "Int64"), ("day", "Date"), ("seen_at", "DateTime64(3)")),
    ), output
    assert test_case.expected_fragment in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseDroppedColumnSinkE2ETestCase(
            description="the next full replace drops the column",
            order_by="order_id",
            expected_second_exit_code=0,
            expected_columns=(("order_id",),),
        ),
        ClickHouseDroppedColumnSinkE2ETestCase(
            description="a sort key using the column stops the sink and keeps the table",
            order_by="(note, order_id)",
            expected_second_exit_code=1,
            expected_columns=(("order_id",), ("note",)),
            expected_fragment="[N016] cannot drop column note: the sort key (note, order_id) uses it",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clickhouse_sink_whose_model_drops_a_column_when_it_replaces_then_the_table_loses_it(
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
    sink_database: str,
    test_case: ClickHouseDroppedColumnSinkE2ETestCase,
) -> None:
    execute_clickhouse_sql(
        config=clickhouse_e2e_config,
        statements=(
            f"CREATE TABLE {sink_database}.orders (order_id Int64, note String) "
            f"ENGINE = MergeTree ORDER BY {test_case.order_by}",
        ),
    )
    runs: list[subprocess.CompletedProcess[str]] = [
        run_sqb(
            command=("--no-color", "build"),
            project_dir=sink_delivery_project(
                tmp_path=tmp_path,
                destination={"kind": "clickhouse", **clickhouse_e2e_config},
                sink_keys=f'loader_schema = "{sink_database}"\n',
                model_sql=_NOTES.format(note=note),
            ),
        )
        for note in (", 'a' AS note", "")
    ]
    output: str = " ".join((runs[-1].stdout + runs[-1].stderr).split())
    columns: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
        config=clickhouse_e2e_config,
        sql=(
            f"SELECT name FROM system.columns WHERE database = '{sink_database}' "
            "AND table = 'orders' AND NOT startsWith(name, '_sqlload_') ORDER BY position"
        ),
    )

    assert tuple(run.returncode for run in runs) == (0, test_case.expected_second_exit_code), [
        run.stdout + run.stderr for run in runs
    ]
    assert columns == test_case.expected_columns, output
    assert test_case.expected_fragment in output, output
    assert "1/2 table orders OK" in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseSinkChangesPlanE2ETestCase(
            description="the plan lists the index and column the replace drops",
            table_sql="(order_id Int64, note String, INDEX idx_note note TYPE bloom_filter) "
            "ENGINE = MergeTree ORDER BY order_id",
            expected_exit_code=0,
            expected_fragments=("drop index idx_note on note", "drop column note"),
            expected_json={
                "changes": [
                    {"change": "drop index", "name": "idx_note", "detail": "on note"},
                    {"change": "drop column", "name": "note", "detail": None},
                ]
            },
            expected_codes=(),
        ),
        ClickHouseSinkChangesPlanE2ETestCase(
            description="a sort key using the column is a plan error naming it",
            table_sql="(order_id Int64, note String) ENGINE = MergeTree ORDER BY (note, order_id)",
            expected_exit_code=1,
            expected_fragments=(
                "N016",
                "cannot drop column note: the sort key (note, order_id) uses it",
            ),
            expected_json={"changes": None},
            expected_codes=("N016",),
        ),
        ClickHouseSinkChangesPlanE2ETestCase(
            description="an unreachable destination leaves the changes unchecked and the plan ready",
            table_sql="(order_id Int64, note String) ENGINE = MergeTree ORDER BY (note, order_id)",
            expected_exit_code=0,
            expected_fragments=("changes not checked",),
            expected_json={"changes": None},
            expected_codes=(),
            destination={"host": "127.0.0.1", "port": 1},
            expected_unchecked=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_clickhouse_replace_sink_whose_model_dropped_a_column_when_planning_then_the_plan_shows_what_drops(
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
    sink_database: str,
    test_case: ClickHouseSinkChangesPlanE2ETestCase,
) -> None:
    execute_clickhouse_sql(
        config=clickhouse_e2e_config,
        statements=(f"CREATE TABLE {sink_database}.orders {test_case.table_sql}",),
    )
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "clickhouse", **clickhouse_e2e_config, **test_case.destination},
        sink_keys=f'loader_schema = "{sink_database}"\n',
        model_sql=_NOTES.format(note=""),
    )
    text: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan"), project_dir=project_dir
    )
    planned: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json"), project_dir=project_dir
    )
    output: str = " ".join((text.stdout + text.stderr).split())
    plan: dict[str, Any] = json.loads(planned.stdout)
    sink: dict[str, object] = plan["sinks"][0]

    assert (text.returncode, planned.returncode) == (test_case.expected_exit_code,) * 2, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert {key: sink.get(key) for key in test_case.expected_json} == test_case.expected_json, sink
    assert ("changes_not_checked" in sink) == test_case.expected_unchecked, sink
    assert plan["has_errors"] == bool(test_case.expected_codes), plan
    assert tuple(warning["code"] for warning in plan["warnings"]) == test_case.expected_codes, plan
