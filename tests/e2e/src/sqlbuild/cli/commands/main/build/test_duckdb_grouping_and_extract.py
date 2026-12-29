"""CUBE, ROLLUP, GROUPING SETS, EXTRACT and a column named by schema, table and column build as DuckDB runs them, and grouped and extracted columns trace to the sales they read."""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    GroupingAndExtractE2ETestCase,
    GroupingLineageE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, query_duckdb, run_sqb

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/duckdb_grouping_and_extract"
_DUCKDB_PROJECT: str = (_FIXTURE / "sqlbuild_project.toml").read_text()
_CLICKHOUSE_PROJECT: str = (
    'name = "duckdb_grouping_and_extract"\nadapter = "clickhouse"\n\n'
    '[connection]\nhost = "127.0.0.1"\nport = 8123\nusername = "default"\n'
    'database = "shop"\nschema = "shop"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        GroupingAndExtractE2ETestCase(
            description="CUBE totals every combination of region and product",
            model="totals_by_cube",
            query="SELECT region, product, total FROM main.totals_by_cube",
            expected_rows=frozenset(
                {
                    ("north", "tea", 10),
                    ("north", "cake", 20),
                    ("south", "tea", 30),
                    ("north", None, 30),
                    ("south", None, 30),
                    (None, "tea", 40),
                    (None, "cake", 20),
                    (None, None, 60),
                }
            ),
        ),
        GroupingAndExtractE2ETestCase(
            description="ROLLUP totals region and product, then region, then everything",
            model="totals_by_rollup",
            query="SELECT region, product, total FROM main.totals_by_rollup",
            expected_rows=frozenset(
                {
                    ("north", "tea", 10),
                    ("north", "cake", 20),
                    ("south", "tea", 30),
                    ("north", None, 30),
                    ("south", None, 30),
                    (None, None, 60),
                }
            ),
        ),
        GroupingAndExtractE2ETestCase(
            description="GROUPING SETS totals each set, the empty one as the grand total",
            model="totals_by_sets",
            query="SELECT region, product, total FROM main.totals_by_sets",
            expected_rows=frozenset(
                {
                    ("north", None, 30),
                    ("south", None, 30),
                    (None, "tea", 40),
                    (None, "cake", 20),
                    (None, None, 60),
                }
            ),
        ),
        GroupingAndExtractE2ETestCase(
            description="EXTRACT groups the sales by their year",
            model="sales_by_year",
            query="SELECT sale_year, total FROM main.sales_by_year",
            expected_rows=frozenset({(2024, 10), (2025, 50)}),
        ),
        GroupingAndExtractE2ETestCase(
            description="a column named by schema, table and column reads that column",
            model="sales_by_full_name",
            query="SELECT region, amount FROM main.sales_by_full_name",
            expected_rows=frozenset({("north", 10), ("north", 20), ("south", 30)}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_grouping_modifiers_and_extract_when_building_then_duckdb_returns_their_rows(
    test_case: GroupingAndExtractE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "duckdb_grouping_and_extract"
    shutil.copytree(_FIXTURE, project_dir)

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", f"+{test_case.model}"),
        project_dir=project_dir,
    )

    output: str = built.stdout + built.stderr
    assert built.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb", sql=test_case.query
    )
    assert len(rows) == len(test_case.expected_rows), rows
    assert frozenset(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        GroupingLineageE2ETestCase(
            description="on DuckDB a CUBE key traces to the column it groups",
            project=_DUCKDB_PROJECT,
            column="totals_by_cube.region",
            expected_trace=("region", "direct"),
        ),
        GroupingLineageE2ETestCase(
            description="on DuckDB an EXTRACT traces to the date it reads",
            project=_DUCKDB_PROJECT,
            column="sales_by_year.sale_year",
            expected_trace=("sale_date", "expression"),
        ),
        GroupingLineageE2ETestCase(
            description="on ClickHouse a CUBE total traces to the amount it sums",
            project=_CLICKHOUSE_PROJECT,
            column="totals_by_cube.total",
            expected_trace=("amount", "aggregation"),
        ),
        GroupingLineageE2ETestCase(
            description="on ClickHouse a ROLLUP key traces to the column it groups",
            project=_CLICKHOUSE_PROJECT,
            column="totals_by_rollup.region",
            expected_trace=("region", "direct"),
        ),
        GroupingLineageE2ETestCase(
            description="on ClickHouse a GROUPING SETS key traces to the column it groups",
            project=_CLICKHOUSE_PROJECT,
            column="totals_by_sets.product",
            expected_trace=("product", "direct"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_grouping_modifiers_and_extract_when_tracing_a_column_then_it_reaches_its_sales_column(
    test_case: GroupingLineageE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "duckdb_grouping_and_extract"
    shutil.copytree(_FIXTURE, project_dir)
    _ = (project_dir / "sqlbuild_project.toml").write_text(test_case.project)

    traced: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "lineage", test_case.column, "--direction", "upstream", "--json"),
        project_dir=project_dir,
    )

    assert traced.returncode == 0, traced.stdout + traced.stderr
    trace: list[dict[str, object]] = json.loads(traced.stdout)["trace"]
    edges: list[tuple[object, object, object]] = [
        (edge["source"]["resource_name"], edge["source"]["column_name"], edge["transform"])  # type: ignore[index]
        for edge in trace
    ]
    assert edges == [("sales", *test_case.expected_trace)], traced.stdout
