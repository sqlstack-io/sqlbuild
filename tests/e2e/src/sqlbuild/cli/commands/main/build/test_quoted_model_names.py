"""E2E coverage that models with quoted names build, rebuild and fully refresh on DuckDB."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    QuotedModelNamesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_QUOTED_MODEL_NAMES: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/quoted_model_names"
_QUOTED_MODEL_NAME_FILES: tuple[str, ...] = (
    "sqlbuild_project.toml",
    "sql/sources/raw.yml",
    "sql/models/large_orders.sql",
    "sql/models/order_totals.sql",
    "sql/models/quoted_quote_orders.sql",
    "sql/models/replaced_orders.sql",
)


@pytest.mark.parametrize(
    "test_case",
    [
        QuotedModelNamesE2ETestCase(
            description="spaced, mixed-case and quote-holding names rebuild without leftovers",
            expected_rows={
                '"large orders"': [(3, Decimal("7.50")), (4, Decimal("9.00"))],
                '"Replaced"': [
                    (1, Decimal("5.00")),
                    (2, Decimal("0.00")),
                    (3, Decimal("7.50")),
                    (4, Decimal("9.00")),
                ],
                "order_totals": [(3, Decimal("7.50")), (4, Decimal("9.00"))],
                '"the ""best"" orders"': [
                    (1, Decimal("5.00")),
                    (2, Decimal("0.00")),
                    (3, Decimal("7.50")),
                    (4, Decimal("9.00")),
                ],
            },
            expected_relations=[
                ("Replaced",),
                ("large orders",),
                ("order_totals",),
                ("raw_orders",),
                ('the "best" orders',),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_quoted_model_names_when_rebuilding_and_fully_refreshing_then_rows_match(
    tmp_path: Path, test_case: QuotedModelNamesE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="quoted_model_names",
        repo_files={
            path: (_QUOTED_MODEL_NAMES / path).read_text(encoding="utf-8")
            for path in _QUOTED_MODEL_NAME_FILES
        },
    )
    db_path: Path = project_dir / "shop.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE main.raw_orders (id INTEGER, amount DECIMAL(10, 2));\n"
            "INSERT INTO main.raw_orders VALUES (1, 5.00), (2, 0.00), (3, 7.50);"
        ),
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    execute_duckdb(db_path=db_path, sql="INSERT INTO main.raw_orders VALUES (4, 9.00);")

    for command in (("--no-color", "build"), ("--no-color", "build", "--full-refresh")):
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=command, project_dir=project_dir
        )

        assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        for relation, rows in test_case.expected_rows.items():
            assert (
                query_duckdb(db_path=db_path, sql=f"SELECT * FROM main.{relation} ORDER BY 1")
                == rows
            ), (command, relation)
        assert (
            query_duckdb(
                db_path=db_path,
                sql=(
                    "SELECT table_name FROM information_schema.tables WHERE table_schema = 'main' "
                    "AND table_name NOT LIKE '\\_sqlbuild\\_%' ESCAPE '\\' ORDER BY table_name"
                ),
            )
            == test_case.expected_relations
        ), command
