"""E2E coverage for a DuckDB model's sink delivering into Postgres through SQLLoad."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb, sink_delivery_project

_ORDERS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy append{entry})),\n);\n\n"
    "SELECT 1 AS order_id\n"
)
_DELIVERED: str = "orders.serving OK"
_BUILD: tuple[str, ...] = ("build",)
_FULL_REFRESH: tuple[str, ...] = ("build", "--full-refresh")


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSinkE2ETestCase(
            description="a build delivers the model's rows into Postgres",
            sink_entry="",
            builds=(_BUILD,),
            expected_exit_codes=(0,),
            expected_fragment=_DELIVERED,
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="a second build appends the model's rows again",
            sink_entry="",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (1,)),
        ),
        PostgresSinkE2ETestCase(
            description="a full refresh reloads the Postgres sink in place",
            sink_entry="",
            builds=(_BUILD, _FULL_REFRESH),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="a plan of a full refresh that reloads a Postgres sink succeeds",
            sink_entry="",
            builds=(_BUILD, ("plan", "--full-refresh")),
            expected_exit_codes=(0, 0),
            expected_fragment="orders sink serving · reload (full refresh)",
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="full_refresh false keeps the sink's append on a full refresh",
            sink_entry=", full_refresh false",
            builds=(_BUILD, _FULL_REFRESH),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (1,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_postgres_sink_when_building_then_sqlload_delivers_or_reloads_it(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresSinkE2ETestCase,
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "postgres", **postgres_e2e_config},
        sink_keys=f'loader_schema = "{sink_schema}"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    table_oid: str = f"SELECT '{sink_schema}.orders'::regclass::oid"
    runs: list[subprocess.CompletedProcess[str]] = []
    oids: list[tuple[tuple[object, ...], ...]] = []
    for argv in test_case.builds:
        runs.append(run_sqb(command=("--no-color", *argv), project_dir=project_dir))
        oids.append(fetch_postgres_rows(sql=table_oid, config=postgres_e2e_config))
    output: str = " ".join((runs[-1].stdout + runs[-1].stderr).split())
    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=f"SELECT order_id FROM {sink_schema}.orders", config=postgres_e2e_config
    )

    assert tuple(run.returncode for run in runs) == test_case.expected_exit_codes, output
    assert test_case.expected_fragment in output, output
    assert rows == test_case.expected_rows, output
    assert oids == [oids[0]] * len(oids), "every build keeps the table SQLLoad first created"
