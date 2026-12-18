"""E2E: a selected model waits for a selected ancestor it reads through an unselected model."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    OrderThroughUnselectedE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/order_through_unselected"


def _project(tmp_path: Path, middle_materialized: str) -> Path:
    models: dict[str, str] = {
        f"sql/models/{path.name}": path.read_text(encoding="utf-8")
        for path in sorted((_FIXTURE / "sql/models").glob("*.sql"))
    }
    models["sql/models/order_view.sql"] = models["sql/models/order_view.sql"].replace(
        "materialized view", f"materialized {middle_materialized}"
    )
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="order_project",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "order_project"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "orders.duckdb"\n'
            ),
            **models,
        },
    )


def _line(output: str, pattern: str) -> int:
    return next(index for index, line in enumerate(output.splitlines()) if re.search(pattern, line))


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
    project_dir: Path = _project(tmp_path, test_case.middle_materialized)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    orders: Path = project_dir / "sql/models/orders.sql"
    _ = orders.write_text(orders.read_text().replace("+ 1 AS", "+ 2 AS"))

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "orders", "order_totals", "--concurrency", "2"),
        project_dir=project_dir,
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert _line(built.stdout, r"\borders\b.*\bOK\b") < _line(
        built.stdout, r"\border_totals START"
    ), built.stdout
    assert query_duckdb(
        db_path=project_dir / "orders.duckdb",
        sql="SELECT (SELECT amount FROM orders) = (SELECT amount FROM order_totals)",
    ) == [(test_case.expected_same_value,)]
