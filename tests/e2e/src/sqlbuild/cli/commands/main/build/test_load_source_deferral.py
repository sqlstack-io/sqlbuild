"""A target's `defer_sources_to` redirects reads of a `load:` source as it does a `@loader`'s, and a
load's cursor bounds wait for the load when the build runs it."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeferredLoadReadsE2ETestCase,
    LoadRunCursorE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    deferred_reads_models,
    deferred_reads_project,
    sqb_without_source_credentials,
    tables_named,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
)

_PROJECT_TOML: str = (
    'name = "shop"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "shop.duckdb"\n\n{lake}\n{settings}\n{targets}'
)
# A bucket no test can list: resolving the deferred table must not touch it.
_S3_LAKE: str = '[connections.lake]\nkind = "s3"\nbucket = "orders-lake"\nregion = "eu-west-1"\n'
_FILES_LAKE: str = '[connections.lake]\nkind = "filesystem"\nroot = "{root}"\n'
_DEFERRING_TARGETS: str = (
    '[targets.dev]\nschema = "dev"\nloader_schema = "raw_dev"\ndefer_sources_to = "prod"\n\n'
    '[targets.prod]\nschema = "prod"\nloader_schema = "raw_prod"\n'
)
_ONE_TARGET: str = '[targets.dev]\nschema = "dev"\nloader_schema = "raw_dev"\n'
# Prod's copies: the load writes into `lake_raw` when it sets that `destination_schema`, and into
# prod's `loader_schema` otherwise. Dev has no copy of its own.
_PROD_TABLES: str = """
CREATE SCHEMA raw_prod;
CREATE TABLE raw_prod.lake__orders (id BIGINT, amount BIGINT, ordered_at TIMESTAMP);
INSERT INTO raw_prod.lake__orders VALUES (1, 10, '2026-12-01 10:00'), (2, 20, '2026-12-02 10:00');
CREATE SCHEMA lake_raw;
CREATE TABLE lake_raw.lake__orders (id BIGINT, amount BIGINT, ordered_at TIMESTAMP);
INSERT INTO lake_raw.lake__orders VALUES
  (1, 10, '2026-12-01 10:00'), (2, 20, '2026-12-02 10:00'), (3, 30, '2026-12-03 10:00');
"""
_LOADER_FILES: dict[str, str] = {"loader.py": "python/nodes/loaders/lake__orders/loader.py"}


@pytest.mark.parametrize(
    "test_case",
    [
        DeferredLoadReadsE2ETestCase(
            description="--no-load reads prod's copy",
            sources_file="lake.yml",
            source_name="lake__orders",
            loader_files={},
            settings="",
            command=("--no-load",),
            expected_totals=(2, 30),
            expected_ids=(1, 2),
        ),
        DeferredLoadReadsE2ETestCase(
            description="auto_load_sources = false reads prod's copy",
            sources_file="lake.yml",
            source_name="lake__orders",
            loader_files={},
            settings="[settings]\nauto_load_sources = false\n",
            command=(),
            expected_totals=(2, 30),
            expected_ids=(1, 2),
        ),
        DeferredLoadReadsE2ETestCase(
            description="a load's own destination_schema wins over prod's loader_schema",
            sources_file="own_schema.yml",
            source_name="lake__orders",
            loader_files={},
            settings="",
            command=("--no-load",),
            expected_totals=(3, 60),
            expected_ids=(1, 2, 3),
        ),
        DeferredLoadReadsE2ETestCase(
            description="a @loader's source reads its cursor bounds from prod's copy too",
            sources_file="loader.yml",
            source_name="lake__orders",
            loader_files=_LOADER_FILES,
            settings="",
            command=("--no-load",),
            expected_totals=(2, 30),
            expected_ids=(1, 2),
        ),
        DeferredLoadReadsE2ETestCase(
            description="a source reading the load's table under another name",
            sources_file="renamed.yml",
            source_name="orders",
            loader_files={},
            settings="",
            command=("--no-load",),
            expected_totals=(2, 30),
            expected_ids=(1, 2),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_dev_deferring_sources_when_building_without_loads_then_models_read_prods_load_table(
    test_case: DeferredLoadReadsE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = deferred_reads_project(
        tmp_path,
        sources=(test_case.sources_file, test_case.source_name),
        toml=_PROJECT_TOML.format(
            lake=_S3_LAKE, settings=test_case.settings, targets=_DEFERRING_TARGETS
        ),
        extra_files=test_case.loader_files,
    )
    db_path: Path = project_dir / "shop.duckdb"
    execute_duckdb(db_path=db_path, sql=_PROD_TABLES)

    built: subprocess.CompletedProcess[str] = sqb_without_source_credentials(
        project_dir, "build", *test_case.command
    )
    # Once daily_orders exists, its plan reads the source's cursor bounds before running anything.
    planned: subprocess.CompletedProcess[str] = sqb_without_source_credentials(
        project_dir, "plan", "--select", "daily_orders", *test_case.command
    )
    # Nothing loads, so a plan of every node, the source included, still reads bounds up front.
    planned_all: subprocess.CompletedProcess[str] = sqb_without_source_credentials(
        project_dir, "plan", *test_case.command
    )
    dev_tables: list[tuple[int]] = query_duckdb(
        db_path=db_path,
        sql="SELECT count(*) FROM information_schema.tables WHERE table_schema = 'raw_dev'",
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert planned.returncode == 0, planned.stdout + planned.stderr
    assert "Failed cursor bounds" not in planned.stdout + planned.stderr, planned.stdout
    assert planned_all.returncode == 0, planned_all.stdout + planned_all.stderr
    assert "computed at run time" not in planned_all.stdout, planned_all.stdout
    assert deferred_reads_models(db_path, "dev") == (
        test_case.expected_totals,
        test_case.expected_ids,
        test_case.expected_ids,
    )
    assert dev_tables == [(0,)]


@pytest.mark.parametrize(
    "test_case",
    [
        LoadRunCursorE2ETestCase(
            description="a dev build loads into dev's own schema and reads prod's copy",
            targets=_DEFERRING_TARGETS,
            expected_loaded=(("lake_raw", 3), ("raw_dev", 1), ("raw_prod", 2)),
            expected_totals=(2, 30),
            expected_ids=(1, 2),
        ),
        LoadRunCursorE2ETestCase(
            description="without deferral, a first build loads before reading cursor bounds",
            targets=_ONE_TARGET,
            expected_loaded=(("lake_raw", 3), ("raw_dev", 1), ("raw_prod", 2)),
            expected_totals=(1, 100),
            expected_ids=(1,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_running_the_load_when_building_then_cursor_bounds_read_the_table_read(
    test_case: LoadRunCursorE2ETestCase, tmp_path: Path
) -> None:
    landing: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="landing",
        repo_files={"orders/1.csv": "id,amount,ordered_at\n1,100,2026-12-01 10:00:00\n"},
    )
    project_dir: Path = deferred_reads_project(
        tmp_path,
        sources=("lake.yml", "lake__orders"),
        toml=_PROJECT_TOML.format(
            lake=_FILES_LAKE.format(root=landing.as_posix()),
            settings="",
            targets=test_case.targets,
        ),
        extra_files={},
    )
    db_path: Path = project_dir / "shop.duckdb"
    execute_duckdb(db_path=db_path, sql=_PROD_TABLES)

    built: subprocess.CompletedProcess[str] = sqb_without_source_credentials(project_dir, "build")

    assert built.returncode == 0, built.stdout + built.stderr
    assert tables_named(db_path, "lake__orders") == test_case.expected_loaded
    assert deferred_reads_models(db_path, "dev") == (
        test_case.expected_totals,
        test_case.expected_ids,
        test_case.expected_ids,
    )
