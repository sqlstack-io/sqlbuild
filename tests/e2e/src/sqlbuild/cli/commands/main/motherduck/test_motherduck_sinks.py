"""Real-warehouse e2e: a DuckDB model's sink delivers into a MotherDuck database through SQLLoad."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.motherduck._test_types import (
    MotherDuckSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.motherduck.helpers import (
    cleanup_motherduck_schema,
    fetch_motherduck_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb, sink_delivery_project
from tests.integration.src.sqlbuild.adapters.motherduck.helpers import (
    build_motherduck_connection_config,
    build_unique_schema_name,
)

_ORDERS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders{entry})),\n);\n\n"
    "SELECT 1 AS order_id UNION ALL SELECT 2 AS order_id\n"
)
_BUILD: tuple[str, ...] = ("build",)


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckSinkE2ETestCase(
            description="two builds append the model's rows to MotherDuck twice",
            sink_entry=", write_strategy append",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_rows=((1,), (1,), (2,), (2,)),
        ),
        MotherDuckSinkE2ETestCase(
            description="two builds merging on the key leave the model's rows once",
            sink_entry=", write_strategy merge, unique_key [order_id]",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_rows=((1,), (2,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_motherduck_sink_when_building_then_sqlload_delivers_into_the_database(
    tmp_path: Path, test_case: MotherDuckSinkE2ETestCase
) -> None:
    _ = build_motherduck_connection_config()
    database: object = fetch_motherduck_rows(schema_name="", sql="SELECT current_database()")[0][0]
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_e2e_sink")
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={
            "kind": "motherduck",
            "database": f"md:{database}",
            "token": "${ENV:SQB_TEST_MOTHERDUCK_TOKEN}",
        },
        sink_keys=f'loader_schema = "{schema_name}"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    try:
        runs: list[subprocess.CompletedProcess[str]] = [
            run_sqb(command=("--no-color", *argv), project_dir=project_dir)
            for argv in test_case.builds
        ]
        output: str = " ".join((runs[-1].stdout + runs[-1].stderr).split())
        assert tuple(run.returncode for run in runs) == test_case.expected_exit_codes, output
        rows: tuple[tuple[object, ...], ...] = fetch_motherduck_rows(
            schema_name=schema_name,
            sql=f"SELECT order_id FROM {schema_name}.orders ORDER BY order_id",
        )
    finally:
        cleanup_motherduck_schema(schema_name=schema_name)

    assert rows == test_case.expected_rows, output
