"""SQLite E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
import time
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite._test_types import (
    RepeatedKeyScaleTestCase,
    RepeatedUniqueKeyTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlite.helpers import (
    execute_sqlite_script,
    sqlite_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_UNIQUE_KEY_CASES,
    prepare_inline_project,
    repeated_key_project_files,
    run_repeated_key_builds,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    [RepeatedUniqueKeyTestCase(**asdict(case)) for case in REPEATED_UNIQUE_KEY_CASES],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_on_sqlite_then_it_follows_its_setting(
    test_case: RepeatedUniqueKeyTestCase,
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "repeated_keys.sqlite"
    execute_sqlite_script(
        db_path=db_path,
        sql="CREATE TABLE raw_orders "
        "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER);",
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files=repeated_key_project_files(
            strategy=test_case.strategy,
            project_toml='name = "repeated_keys"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
            f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n',
            source_schema="main",
        ),
    )

    second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
        rows=(test_case.initial_rows, test_case.loaded_rows),
        second_command=test_case.second_command,
        expected=(test_case.expected_second_exit_code, test_case.expected_fragments),
        project_dir=project_dir,
        load=lambda rows: execute_sqlite_script(
            db_path=db_path,
            sql=f"DELETE FROM raw_orders; INSERT INTO raw_orders VALUES {rows};",
        ),
    )

    assert (
        sqlite_rows(
            db_path=db_path,
            sql="SELECT id, updated_at, amount FROM analytics__merged ORDER BY id, updated_at, amount",
        )
        == test_case.expected_rows
    ), second.stdout + second.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyScaleTestCase(
            description="a delete_insert over a large table with NULL keys compares rows by joins",
            strategy="incremental_strategy delete_insert,\n  unique_key [id],\n  newest_by updated_at,",
            table_rows=200_000,
            batch_keys=2_000,
            expected_note="1001 older rows skipped",
            expected_max_seconds=30.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_large_newest_by_table_when_a_batch_arrives_on_sqlite_then_the_build_stays_fast(
    test_case: RepeatedKeyScaleTestCase,
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "repeated_keys.sqlite"
    execute_sqlite_script(
        db_path=db_path,
        sql="CREATE TABLE raw_orders "
        "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER); "
        "INSERT INTO raw_orders WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n "
        f"WHERE i < {test_case.table_rows}) SELECT i, 0, 5, i FROM n; "
        "INSERT INTO raw_orders VALUES (NULL, 0, 5, 0);",
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files=repeated_key_project_files(
            strategy=test_case.strategy,
            project_toml='name = "repeated_keys"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
            f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n',
            source_schema="main",
        ),
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    execute_sqlite_script(
        db_path=db_path,
        sql="DELETE FROM raw_orders; INSERT INTO raw_orders WITH RECURSIVE n(i) AS (SELECT 1 "
        f"UNION ALL SELECT i + 1 FROM n WHERE i < {test_case.batch_keys}) "
        "SELECT i * 50, 0, 4 + i % 2 * 2, -i FROM n; "
        "INSERT INTO raw_orders VALUES (NULL, 0, 3, -1);",
    )

    started: float = time.monotonic()
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    elapsed: float = time.monotonic() - started

    output: str = second.stdout + second.stderr
    assert second.returncode == 0, output
    assert test_case.expected_note in output, output
    assert elapsed < test_case.expected_max_seconds, output
