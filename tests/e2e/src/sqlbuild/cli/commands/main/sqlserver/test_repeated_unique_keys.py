"""SQL Server E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    RepeatedUniqueKeyTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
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
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_on_sqlserver_then_it_follows_its_setting(
    test_case: RepeatedUniqueKeyTestCase,
    tmp_path: Path,
) -> None:
    sqlserver_e2e_config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    ensure_sqlserver_schema_ready(schema_name=schema, config=sqlserver_e2e_config)
    try:
        execute_sqlserver_sql(
            sql=f"CREATE TABLE [{schema}].[raw_orders] "
            "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER)",
            config=sqlserver_e2e_config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="repeated_keys",
            repo_files=repeated_key_project_files(
                strategy=test_case.strategy,
                project_toml=build_sqlserver_project_toml(
                    project_name="repeated_keys", schema_name=schema, config=sqlserver_e2e_config
                ),
                source_schema=schema,
            ),
        )

        second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
            rows=(test_case.initial_rows, test_case.loaded_rows),
            second_command=test_case.second_command,
            expected=(test_case.expected_second_exit_code, test_case.expected_fragments),
            project_dir=project_dir,
            load=lambda rows: execute_sqlserver_sql(
                sql=f"DELETE FROM [{schema}].[raw_orders]; "
                f"INSERT INTO [{schema}].[raw_orders] VALUES {rows}",
                config=sqlserver_e2e_config,
            ),
        )

        assert (
            fetch_sqlserver_rows(
                sql=f"SELECT id, updated_at, amount FROM [{schema}].[merged] "
                "ORDER BY id, updated_at, amount",
                config=sqlserver_e2e_config,
            )
            == test_case.expected_rows
        ), second.stdout + second.stderr
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=sqlserver_e2e_config)
