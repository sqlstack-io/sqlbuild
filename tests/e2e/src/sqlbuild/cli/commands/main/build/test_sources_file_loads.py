"""Several loads in one sources file: each takes the file's `load_defaults`, runs as its own node, and keeps its table and state when it moves between files or from `load:` to `loads:`."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    LoadLayoutMoveE2ETestCase,
    SourcesFileLoadsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    plan_lines,
    several_loads_project,
    sqb,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, query_duckdb

# Two files loads written three ways: one loads list, a load: file each, and a one-entry list.
_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/loads/several_loads"
_ONE_FILE: str = (_FIXTURE / "shop.yml").read_text(encoding="utf-8")
_SINGLE_ORDERS: str = (_FIXTURE / "orders.yml").read_text(encoding="utf-8")
_SINGLE_CUSTOMERS: str = (_FIXTURE / "customers.yml").read_text(encoding="utf-8")
_LISTED_CUSTOMERS: str = (_FIXTURE / "crm_customers.yml").read_text(encoding="utf-8")
_COUNTS: str = "SELECT (SELECT count(*) FROM shop__orders), (SELECT count(*) FROM shop__customers)"
_LOAD_RESULTS: str = (
    "SELECT node_name, status FROM _sqlbuild_node_results "
    "WHERE node_type = 'load' ORDER BY node_name, status"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SourcesFileLoadsE2ETestCase(
            description="each load of a loads list builds alone when selected, then with the rest",
            orders_format="csv",
            expected_first_exit_code=0,
            expected_first_tables=("shop__orders",),
            expected_exit_code=0,
            expected_results=(
                ("customers", "success"),
                ("orders", "success"),
                ("orders", "success"),
            ),
        ),
        SourcesFileLoadsE2ETestCase(
            description="a load failing on its own setting fails alone, beside the load taking the default",
            orders_format="parquet",
            expected_first_exit_code=1,
            expected_first_tables=(),
            expected_exit_code=1,
            expected_results=(
                ("customers", "success"),
                ("orders", "failed"),
                ("orders", "failed"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sources_file_of_several_loads_when_building_then_each_is_its_own_node(
    test_case: SourcesFileLoadsE2ETestCase, tmp_path: Path
) -> None:
    sources: str = _ONE_FILE.replace(
        "    path: orders/\n", f"    path: orders/\n    format: {test_case.orders_format}\n"
    )
    project_dir: Path = several_loads_project(tmp_path, {"sql/sources/shop.yml": sources})

    first: subprocess.CompletedProcess[str] = sqb(project_dir, "build", "--select", "load:orders")
    tables: list[tuple[str]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT table_name FROM information_schema.tables "
        "WHERE table_name LIKE 'shop__%' ORDER BY 1",
    )
    built: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    results: list[tuple[str, str]] = query_duckdb(
        db_path=project_dir / "shop.duckdb", sql=_LOAD_RESULTS
    )

    assert first.returncode == test_case.expected_first_exit_code, first.stdout + first.stderr
    assert tuple(row[0] for row in tables) == test_case.expected_first_tables
    assert built.returncode == test_case.expected_exit_code, built.stdout + built.stderr
    assert tuple(results) == test_case.expected_results, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        LoadLayoutMoveE2ETestCase(
            description="two load: files become one loads list sharing defaults",
            before={
                "sql/sources/orders.yml": _SINGLE_ORDERS,
                "sql/sources/customers.yml": _SINGLE_CUSTOMERS,
            },
            after={"sql/sources/shop.yml": _ONE_FILE},
            expected_counts=(2, 3),
        ),
        LoadLayoutMoveE2ETestCase(
            description="one loads list splits into a load: file and a loads file in a folder",
            before={"sql/sources/shop.yml": _ONE_FILE},
            after={
                "sql/sources/orders.yml": _SINGLE_ORDERS,
                "sql/sources/crm/customers.yml": _LISTED_CUSTOMERS,
            },
            expected_counts=(2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loads_moved_between_files_when_building_then_nothing_reloads(
    test_case: LoadLayoutMoveE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = several_loads_project(tmp_path, test_case.before)
    built: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    planned_before: subprocess.CompletedProcess[str] = sqb(project_dir, "plan")
    for relative_path in test_case.before:
        (project_dir / relative_path).unlink()
    for relative_path, contents in test_case.after.items():
        path: Path = project_dir / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        _ = path.write_text(contents, encoding="utf-8")

    planned_after: subprocess.CompletedProcess[str] = sqb(project_dir, "plan")
    rebuilt: subprocess.CompletedProcess[str] = sqb(project_dir, "build")
    counts: list[tuple[int, int]] = query_duckdb(db_path=project_dir / "shop.duckdb", sql=_COUNTS)

    assert built.returncode == 0, built.stdout + built.stderr
    assert planned_after.returncode == 0, planned_after.stdout + planned_after.stderr
    assert plan_lines(planned_after) == plan_lines(planned_before), test_case.description
    assert "up to date   shop__orders (1 file)" in planned_after.stdout, planned_after.stdout
    assert rebuilt.returncode == 0, rebuilt.stdout + rebuilt.stderr
    assert counts == [test_case.expected_counts], test_case.description
