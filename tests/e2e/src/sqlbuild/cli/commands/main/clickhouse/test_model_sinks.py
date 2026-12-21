"""E2E coverage for a DuckDB model's sink delivering into ClickHouse through SQLLoad."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseExportedSinkE2ETestCase,
    ClickHouseSinkE2ETestCase,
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
