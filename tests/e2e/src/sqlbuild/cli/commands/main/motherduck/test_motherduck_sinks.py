"""Real-warehouse e2e: a DuckDB model's sink into MotherDuck, refused until delivery is verified."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.motherduck._test_types import (
    MotherDuckSinkE2ETestCase,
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
_REFUSED: str = (
    "[targets.prod.sinks.serving] loads into connection 'serving', but sinks into MotherDuck "
    "connections aren't supported yet"
)


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckSinkE2ETestCase(
            description="an appending MotherDuck sink is refused by name",
            sink_entry=", write_strategy append",
            expected_exit_code=1,
            expected_fragment=_REFUSED,
        ),
        MotherDuckSinkE2ETestCase(
            description="a merging MotherDuck sink is refused by name",
            sink_entry=", write_strategy merge, unique_key [order_id]",
            expected_exit_code=1,
            expected_fragment=_REFUSED,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_motherduck_sink_when_building_then_compile_refuses_it_until_supported(
    tmp_path: Path, test_case: MotherDuckSinkE2ETestCase
) -> None:
    _ = build_motherduck_connection_config()
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_e2e_sink")
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={
            "kind": "motherduck",
            "database": "md:my_db",
            "token": "${ENV:SQB_TEST_MOTHERDUCK_TOKEN}",
        },
        sink_keys=f'loader_schema = "{schema_name}"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = " ".join((result.stdout + result.stderr).split())

    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
