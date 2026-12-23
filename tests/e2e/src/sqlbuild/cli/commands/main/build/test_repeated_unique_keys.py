"""DuckDB E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    RepeatedUniqueKeyBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_UNIQUE_KEY_CASES,
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    repeated_key_project_files,
    run_repeated_key_builds,
    run_sqb,
)

_MERGE: str = "incremental_strategy merge,\n  unique_key [id],"
_PROJECT_TOML: str = 'name = "repeated_keys"\nadapter = "duckdb"\n\n[connection]\ndatabase = "repeated_keys.duckdb"\n'
_BUILD: tuple[str, ...] = ("--no-color", "build")


def _prepare(*, strategy: str, tmp_path: Path) -> tuple[Path, Path]:
    """A project over an empty `main.raw_orders`, with its directory and database."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files=repeated_key_project_files(
            strategy=strategy, project_toml=_PROJECT_TOML, source_schema="main"
        ),
    )
    db_path: Path = project_dir / "repeated_keys.duckdb"
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(
            "CREATE TABLE main.raw_orders "
            "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER)"
        )
    return project_dir, db_path


def _load(db_path: Path, rows: str) -> None:
    with duckdb.connect(str(db_path)) as connection:
        connection.execute("DELETE FROM main.raw_orders")
        connection.execute(f"INSERT INTO main.raw_orders VALUES {rows}")


@pytest.mark.parametrize(
    "test_case",
    [RepeatedUniqueKeyBuildE2ETestCase(**asdict(case)) for case in REPEATED_UNIQUE_KEY_CASES],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_then_the_build_follows_its_setting(
    test_case: RepeatedUniqueKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir, db_path = _prepare(strategy=test_case.strategy, tmp_path=tmp_path)

    second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
        test_case=test_case,
        project_dir=project_dir,
        load=lambda rows: _load(db_path, rows),
    )

    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id, updated_at, amount",
    )
    assert tuple(rows) == test_case.expected_rows, second.stdout + second.stderr


def _first_build(*, strategy: str, rows: str, tmp_path: Path) -> tuple[Path, str, int]:
    """Build a new project whose source holds `rows`; its database, output and exit code."""

    project_dir, db_path = _prepare(strategy=strategy, tmp_path=tmp_path)
    _load(db_path, rows)
    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
    return db_path, build.stdout + build.stderr, build.returncode


def test_given_a_merge_model_when_its_first_build_repeats_a_key_then_no_table_is_left(
    tmp_path: Path,
) -> None:
    db_path, output, exit_code = _first_build(
        strategy=_MERGE, rows="(NULL, 0, 1, 1), (1, 0, 2, 2), (NULL, 0, 2, 3)", tmp_path=tmp_path
    )

    assert exit_code == 1, output
    fragment: str
    for fragment in ("R018", "id=NULL (2 rows)"):
        assert fragment in output, output
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'merged'",
    ) == [(0,)], output


def test_given_a_newest_by_model_when_its_first_build_repeats_a_key_then_the_newest_row_stays(
    tmp_path: Path,
) -> None:
    db_path, output, exit_code = _first_build(
        strategy=f"{_MERGE}\n  newest_by updated_at,",
        rows="(1, 0, 1, 1), (1, 0, 3, 3), (1, 0, 2, 2), (2, 0, 1, 4)",
        tmp_path=tmp_path,
    )

    assert exit_code == 0, output
    assert query_duckdb(
        db_path=db_path, sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id"
    ) == [(1, 3, 3), (2, 1, 4)], output


_EDGE_CASE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/repeated_keys"


def test_given_the_repeated_keys_edge_case_when_building_then_each_key_keeps_its_newest_row(
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files={
            str(path.relative_to(_EDGE_CASE)): path.read_text(encoding="utf-8")
            for path in sorted(_EDGE_CASE.rglob("*"))
            if path.is_file()
        },
    )

    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)

    output: str = build.stdout + build.stderr
    assert build.returncode == 0, output
    db_path: Path = project_dir / "shop.duckdb"
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT order_id, status FROM main.latest_order_status ORDER BY order_id",
    ) == [(1, "shipped"), (2, "cancelled"), (None, "paid")], output
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT order_id, status FROM main.latest_order_sequence ORDER BY order_id",
    ) == [(1, "shipped"), (2, "cancelled"), (3, "paid"), (None, "paid")], output
