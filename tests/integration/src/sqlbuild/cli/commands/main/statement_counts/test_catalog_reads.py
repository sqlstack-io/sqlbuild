"""Catalog reads real DuckDB builds and clones make, counted against the size of the project and catalog.

A whole-catalog read scans every relation in the warehouse, so its cost grows with the catalog; a
build may make only a fixed number of them. Per model, a build may read only that one relation's
columns, and before a swap check the destination's kind. A clone prepares and finalizes with the same
statements however many objects it copies.
"""

from __future__ import annotations

import math
from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.commands.main.statement_counts._test_types import (
    CatalogReadTestCase,
    ClonePreparationTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.statement_counts.helpers import (
    budgeted,
    clone_phases,
    run_counted,
    write_clone_project,
    write_table_chain_project,
)

_WHOLE_CATALOG_PREFIXES: tuple[str, ...] = (
    "INFORMATION_SCHEMA ",
    "CATALOG DUCKDB_TABLES",
    "CATALOG DUCKDB_COLUMNS",
)
_ONE_RELATION_PREFIXES: tuple[str, ...] = ("CATALOG PRAGMA_TABLE_INFO", "CATALOG DUCKDB_VIEWS")
_BUILDS: tuple[tuple[str, ...], ...] = (("build",), ("build", "--full-refresh"))
# A clone's objects start with these; what it sends before the first prepares it and after the last
# finalizes it.
_CLONE_OBJECT_KINDS: tuple[str, ...] = (
    "DROP TABLE relation",
    "CREATE TABLE relation",
    "CREATE VIEW relation",
)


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


@pytest.mark.parametrize(
    "test_case",
    [
        ClonePreparationTestCase(
            description="a clone of 20 tables and one of 2,000 tables, with a view per ten",
            sizes=(20, 2_000),
            expected_preparation={
                "CREATE": 1,
                "INFORMATION_SCHEMA COLUMNS": 1,
                "INFORMATION_SCHEMA TABLES": 3,
                "SELECT": 1,
            },
            expected_finalization={
                "CREATE TABLE IF NOT EXISTS _sqlbuild_fingerprints": 1,
                "INFORMATION_SCHEMA COLUMNS": 1,
                "INFORMATION_SCHEMA TABLES": 1,
                "SELECT": 1,
            },
            fingerprints_per_insert=50,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_larger_clones_when_cloning_then_preparation_sends_the_same_statements(
    test_case: ClonePreparationTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    runs: list[tuple[int, str, dict[str, int], tuple[str, ...]]] = [
        run_counted(
            project_dir=write_clone_project(project_dir=tmp_path / f"clone_{size}", models=size),
            args=("clone", "--from", "prod", "--to", "dev"),
            capsys=capsys,
        )
        for size in test_case.sizes
    ]

    assert [(run[0], *clone_phases(run[3], _CLONE_OBJECT_KINDS)) for run in runs] == [
        (
            0,
            test_case.expected_preparation,
            dict(zip(_CLONE_OBJECT_KINDS, (size, size, size // 10), strict=True)),
            {
                **test_case.expected_finalization,
                "INSERT _sqlbuild_fingerprints": math.ceil(
                    size / test_case.fingerprints_per_insert
                ),
            },
        )
        for size in test_case.sizes
    ], "".join(run[1][-2000:] for run in runs)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
