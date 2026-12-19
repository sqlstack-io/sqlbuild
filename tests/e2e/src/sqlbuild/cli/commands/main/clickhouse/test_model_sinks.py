"""E2E coverage for a DuckDB model's sink delivering into ClickHouse through SQLLoad."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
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
