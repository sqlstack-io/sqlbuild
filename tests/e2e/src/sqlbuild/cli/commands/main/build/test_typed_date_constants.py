"""E2E coverage: typed date constants compare as dates and build typed columns."""

from __future__ import annotations

from pathlib import Path
from subprocess import CompletedProcess
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    TypedDateConstantE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_MODEL_SQL: str = (
    'MODEL (description "Orders placed since the cutoff.", materialized table);\n\n'
    "WITH orders(order_id, ordered_at) AS (\n"
    "  VALUES (1, TIMESTAMP '2024-12-31 23:00:00'), (2, TIMESTAMP '2025-01-02 00:00:00')\n"
    ")\n"
    'SELECT order_id, @const("cutoff") AS cutoff\n'
    "FROM orders\n"
    'WHERE ordered_at >= @const("cutoff")\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        TypedDateConstantE2ETestCase(
            description="a date constant",
            constant_type="date",
            value="2025-01-01",
            expected_type="DATE",
        ),
        TypedDateConstantE2ETestCase(
            description="a timestamp constant",
            constant_type="timestamp",
            value="2025-01-01 00:00:00",
            expected_type="TIMESTAMP",
        ),
        TypedDateConstantE2ETestCase(
            description="a timestamptz constant",
            constant_type="timestamptz",
            value="2025-01-01T00:00:00Z",
            expected_type="TIMESTAMP WITH TIME ZONE",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_typed_date_constant_when_building_then_it_filters_and_types_the_column(
    test_case: TypedDateConstantE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n[connection]\ndatabase = "orders.duckdb"\n'
            ),
            "sql/models/_constants/cutoff.sql": (
                f"CONSTANT (name cutoff, type {test_case.constant_type}, "
                f'value "{test_case.value}");\n'
            ),
            "sql/models/recent_orders.sql": _MODEL_SQL,
        },
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "orders.duckdb",
        sql=(
            "SELECT order_id, typeof(cutoff), CAST(cutoff AS VARCHAR) LIKE '2025-01-01%' "
            "FROM recent_orders"
        ),
    )

    assert rows == [(2, test_case.expected_type, True)]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
