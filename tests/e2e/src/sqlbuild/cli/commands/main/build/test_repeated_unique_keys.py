"""DuckDB E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from pathlib import Path
from textwrap import dedent

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    RepeatedUniqueKeyBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_MERGE: str = "incremental_strategy merge,\n  unique_key [id],"
_NEWEST: str = f"{_MERGE}\n  newest_by updated_at,"
_DELETE_INSERT: str = "incremental_strategy delete_insert,\n  unique_key [id],"
_APPEND: str = "incremental_strategy append,"
_BUILD: tuple[str, ...] = ("--no-color", "build")
_FULL_REFRESH: tuple[str, ...] = ("--no-color", "build", "--full-refresh")


def _project_files(strategy: str) -> dict[str, str]:
    model: str = dedent(
        """
        MODEL (description "Latest amount per order.",
          materialized incremental,
          {strategy}
        );

        SELECT id, updated_at, amount FROM __source("orders")
        """
    ).strip()
    return {
        "sqlbuild_project.toml": 'name = "repeated_keys"\nadapter = "duckdb"\n\n'
        '[connection]\ndatabase = "repeated_keys.duckdb"\n',
        "sql/sources/raw.yml": "sources:\n  - name: orders\n    description: Order updates.\n"
        "    schema: main\n    table: raw_orders\n",
        "sql/models/merged.sql": model.replace("{strategy}", strategy) + "\n",
    }


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedUniqueKeyBuildE2ETestCase(
            description="a merge refuses a new key the batch repeats and writes nothing",
            strategy=_MERGE,
            initial_rows="(1, 1, 1), (2, 2, 2)",
            loaded_rows="(3, 2, 3), (3, 2, 4)",
            second_command=_BUILD,
            expected_second_exit_code=1,
            expected_fragments=("R018", "id=3 (2 rows)", "No rows from this replay were written"),
            expected_rows=((1, 1, 1), (2, 2, 2)),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="a merge refuses an existing key the batch repeats with its own code",
            strategy=_MERGE,
            initial_rows="(1, 1, 1), (2, 2, 2)",
            loaded_rows="(1, 2, 3), (1, 2, 4)",
            second_command=_BUILD,
            expected_second_exit_code=1,
            expected_fragments=("R018", "id=1 (2 rows)"),
            expected_rows=((1, 1, 1), (2, 2, 2)),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="a keyed delete_insert refuses a repeated key and writes nothing",
            strategy=_DELETE_INSERT,
            initial_rows="(1, 1, 1)",
            loaded_rows="(1, 2, 3), (1, 3, 4), (2, 1, 5)",
            second_command=_BUILD,
            expected_second_exit_code=1,
            expected_fragments=("R018", "id=1 (2 rows)"),
            expected_rows=((1, 1, 1),),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="newest_by keeps the highest value, a NULL losing, and skips older rows",
            strategy=_NEWEST,
            initial_rows="(1, 5, 10), (2, 5, 20)",
            loaded_rows="(1, 7, 11), (1, 6, 12), (1, NULL, 13), (2, 4, 21), (3, NULL, 30)",
            second_command=_BUILD,
            expected_second_exit_code=0,
            expected_fragments=("1 older row skipped: newest_by updated_at",),
            expected_rows=((1, 7, 11), (2, 5, 20), (3, None, 30)),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="newest_by lets a tie with the table overwrite and a NULL never overwrite",
            strategy=_NEWEST,
            initial_rows="(1, 5, 10), (2, 5, 20)",
            loaded_rows="(1, 5, 11), (2, NULL, 21)",
            second_command=_BUILD,
            expected_second_exit_code=0,
            expected_fragments=("1 older row skipped: newest_by updated_at",),
            expected_rows=((1, 5, 11), (2, 5, 20)),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="newest_by refuses rows of one key that tie on every newest_by column",
            strategy=_NEWEST,
            initial_rows="(1, 5, 10)",
            loaded_rows="(1, 7, 11), (1, 7, 12)",
            second_command=_BUILD,
            expected_second_exit_code=1,
            expected_fragments=("R018", "tie on newest_by (updated_at)", "id=1 (2 rows)"),
            expected_rows=((1, 5, 10),),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="an append model keeps every repeated row",
            strategy=_APPEND,
            initial_rows="(1, 1, 1)",
            loaded_rows="(1, 2, 2), (1, 2, 3)",
            second_command=_BUILD,
            expected_second_exit_code=0,
            expected_fragments=(),
            expected_rows=((1, 1, 1), (1, 2, 2), (1, 2, 3)),
        ),
        RepeatedUniqueKeyBuildE2ETestCase(
            description="a full refresh rebuilds a merge model's repeated rows unchanged",
            strategy=_MERGE,
            initial_rows="(1, 1, 1)",
            loaded_rows="(1, 2, 2), (1, 2, 3)",
            second_command=_FULL_REFRESH,
            expected_second_exit_code=0,
            expected_fragments=(),
            expected_rows=((1, 2, 2), (1, 2, 3)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_then_the_build_follows_its_setting(
    test_case: RepeatedUniqueKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files=_project_files(test_case.strategy),
    )
    db_path: Path = project_dir / "repeated_keys.duckdb"
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(
            "CREATE TABLE main.raw_orders (id INTEGER, updated_at INTEGER, amount INTEGER)"
        )
        connection.execute(f"INSERT INTO main.raw_orders VALUES {test_case.initial_rows}")
    first: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    with duckdb.connect(str(db_path)) as connection:
        connection.execute("DELETE FROM main.raw_orders")
        connection.execute(f"INSERT INTO main.raw_orders VALUES {test_case.loaded_rows}")

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.second_command, project_dir=project_dir
    )

    output: str = second.stdout + second.stderr
    assert second.returncode == test_case.expected_second_exit_code, output
    fragment: str
    for fragment in test_case.expected_fragments:
        assert fragment in output, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id, updated_at, amount",
    )
    assert tuple(rows) == test_case.expected_rows, output


def _first_build(*, strategy: str, rows: str, tmp_path: Path) -> tuple[Path, str, int]:
    """Build a new project whose source holds `rows`; its database, output and exit code."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="repeated_keys", repo_files=_project_files(strategy)
    )
    db_path: Path = project_dir / "repeated_keys.duckdb"
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(
            "CREATE TABLE main.raw_orders (id INTEGER, updated_at INTEGER, amount INTEGER)"
        )
        connection.execute(f"INSERT INTO main.raw_orders VALUES {rows}")
    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
    return db_path, build.stdout + build.stderr, build.returncode


def test_given_a_merge_model_when_its_first_build_repeats_a_key_then_no_table_is_left(
    tmp_path: Path,
) -> None:
    db_path, output, exit_code = _first_build(
        strategy=_MERGE, rows="(NULL, 1, 1), (1, 2, 2), (NULL, 2, 3)", tmp_path=tmp_path
    )

    assert exit_code == 1, output
    fragment: str
    for fragment in ("R018", "id=NULL (2 rows)", "No rows from this build were written"):
        assert fragment in output, output
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'merged'",
    ) == [(0,)], output


def test_given_a_newest_by_model_when_its_first_build_repeats_a_key_then_the_newest_row_stays(
    tmp_path: Path,
) -> None:
    db_path, output, exit_code = _first_build(
        strategy=_NEWEST, rows="(1, 1, 1), (1, 3, 3), (1, 2, 2), (2, 1, 4)", tmp_path=tmp_path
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
