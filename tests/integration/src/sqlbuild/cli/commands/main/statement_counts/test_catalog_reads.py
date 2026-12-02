"""Catalog reads real DuckDB builds make, counted against the size of the project and catalog.

A whole-catalog read scans every relation in the warehouse, so its cost grows with the catalog; a
build may make only a fixed number of them. Per model, a build may read only that one relation's
columns, and before a swap check the destination's kind.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.commands.main.statement_counts._test_types import (
    CatalogReadTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.statement_counts.helpers import (
    budgeted,
    run_counted,
    write_table_chain_project,
)

_WHOLE_CATALOG_PREFIXES: tuple[str, ...] = (
    "INFORMATION_SCHEMA ",
    "CATALOG DUCKDB_TABLES",
    "CATALOG DUCKDB_COLUMNS",
)
_ONE_RELATION_PREFIXES: tuple[str, ...] = ("CATALOG PRAGMA_TABLE_INFO", "CATALOG DUCKDB_VIEWS")
_BUILDS: tuple[tuple[str, ...], ...] = (("build",), ("build", "--full-refresh"))


@pytest.mark.parametrize(
    "test_case",
    [
        CatalogReadTestCase(
            description="10 models among 10 tables and 100 models among 1,000 tables",
            sizes=((10, 10), (100, 1_000)),
            # Each build also describes _sqlbuild_consumption once, so a node's success can supersede
            # executions of runs that ended (approved exception to the fixed-read budget).
            expected_whole_catalog_reads=(
                {"INFORMATION_SCHEMA COLUMNS": 1, "INFORMATION_SCHEMA TABLES": 4},
                {"INFORMATION_SCHEMA COLUMNS": 2, "INFORMATION_SCHEMA TABLES": 3},
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_larger_projects_and_catalogs_when_building_then_whole_catalog_reads_stay_fixed(
    test_case: CatalogReadTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    measured: list[tuple[int, tuple[dict[str, int], ...], tuple[dict[str, int], ...]]] = []
    models: int
    unrelated: int
    for models, unrelated in test_case.sizes:
        project_dir: Path = write_table_chain_project(
            project_dir=tmp_path / f"models_{models}", models=models, unrelated_tables=unrelated
        )
        runs: tuple[tuple[int, str, dict[str, int], tuple[str, ...]], ...] = tuple(
            run_counted(project_dir=project_dir, args=args, capsys=capsys) for args in _BUILDS
        )
        assert [run[0] for run in runs] == [0, 0], "".join(run[1] for run in runs)
        measured.append(
            (
                models,
                tuple(budgeted(run[2], _WHOLE_CATALOG_PREFIXES) for run in runs),
                tuple(budgeted(run[2], _ONE_RELATION_PREFIXES) for run in runs),
            )
        )

    assert measured == [
        (
            models,
            test_case.expected_whole_catalog_reads,
            (
                {"CATALOG PRAGMA_TABLE_INFO": models},
                {"CATALOG DUCKDB_VIEWS": models, "CATALOG PRAGMA_TABLE_INFO": models},
            ),
        )
        for models, _ in test_case.sizes
    ]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
