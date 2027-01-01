"""E2E: what a build runs waits for a selected ancestor it reads through an unselected model."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    OrderThroughUnselectedE2ETestCase,
    ReadThroughUnselectedE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    order_through_unselected_project,
    output_line,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import query_duckdb, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        OrderThroughUnselectedE2ETestCase(
            description="through a view, the reader starts after and reads the new value",
            middle_materialized="view",
            expected_same_value=True,
        ),
        OrderThroughUnselectedE2ETestCase(
            description="through a table, the reader starts after and reads the stored table",
            middle_materialized="table",
            expected_same_value=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unselected_model_between_two_selected_ones_when_built_concurrently_then_the_reader_waits(
    tmp_path: Path, test_case: OrderThroughUnselectedE2ETestCase
) -> None:
    project_dir: Path = order_through_unselected_project(tmp_path, test_case.middle_materialized)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    orders: Path = project_dir / "sql/models/orders.sql"
    _ = orders.write_text(orders.read_text().replace("+ 1 AS", "+ 2 AS"))

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", "orders", "order_totals", "--concurrency", "2"),
        project_dir=project_dir,
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert output_line(built.stdout, r"\borders\b.*\bOK\b") < output_line(
        built.stdout, r"\border_totals START"
    ), built.stdout
    assert query_duckdb(
        db_path=project_dir / "orders.duckdb",
        sql="SELECT (SELECT amount FROM orders) = (SELECT amount FROM order_totals)",
    ) == [(test_case.expected_same_value,)]


@pytest.mark.parametrize(
    "test_case",
    [
        ReadThroughUnselectedE2ETestCase(
            description="a gating audit over the view starts after orders",
            select=("orders", "regions", "region_totals"),
            expected_after_orders=r"\borders_in_regions START",
        ),
        ReadThroughUnselectedE2ETestCase(
            description="a Python asset reading the view starts after orders",
            select=("orders", "order_report"),
            expected_after_orders=r"\border_report START",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unselected_view_between_orders_and_a_reader_when_built_concurrently_then_the_reader_waits(
    tmp_path: Path, test_case: ReadThroughUnselectedE2ETestCase
) -> None:
    project_dir: Path = order_through_unselected_project(tmp_path, "view")
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.select, "--concurrency", "4"),
        project_dir=project_dir,
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert output_line(built.stdout, r"\borders\b.*\bOK\b") < output_line(
        built.stdout, test_case.expected_after_orders
    ), built.stdout
