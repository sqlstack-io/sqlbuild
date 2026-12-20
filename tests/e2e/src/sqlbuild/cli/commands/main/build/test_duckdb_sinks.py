"""E2E coverage for a DuckDB model's sink delivering into a DuckDB file through SQLLoad."""

from __future__ import annotations

import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import DuckDbSinkE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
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
_TWICE: tuple[tuple[object, ...], ...] = ((1,), (1,), (2,), (2,))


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
        DuckDbSinkE2ETestCase(
            description="a sink into the build's own DuckDB file delivers through its connection",
            destination=_BUILD_FILE,
            sink_entry=", write_strategy append",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=_TWICE,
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
