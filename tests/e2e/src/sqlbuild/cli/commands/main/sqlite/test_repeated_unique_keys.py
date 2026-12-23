"""SQLite E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite._test_types import (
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
        test_case=test_case,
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
