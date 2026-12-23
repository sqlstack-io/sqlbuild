"""PostgreSQL E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    RepeatedUniqueKeyTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    execute_postgres_sql,
    fetch_postgres_rows,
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
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_on_postgres_then_it_follows_its_setting(
    test_case: RepeatedUniqueKeyTestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    ensure_postgres_schema_ready(schema_name=schema, config=postgres_e2e_config)
    try:
        execute_postgres_sql(
            sql=f"CREATE TABLE {schema}.raw_orders "
            "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER)",
            config=postgres_e2e_config,
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="repeated_keys",
            repo_files=repeated_key_project_files(
                strategy=test_case.strategy,
                project_toml=build_postgres_project_toml(
                    project_name="repeated_keys", schema_name=schema, config=postgres_e2e_config
                ),
                source_schema=schema,
            ),
        )

        second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
            rows=(test_case.initial_rows, test_case.loaded_rows),
            second_command=test_case.second_command,
            expected=(test_case.expected_second_exit_code, test_case.expected_fragments),
            project_dir=project_dir,
            load=lambda rows: execute_postgres_sql(
                sql=f"DELETE FROM {schema}.raw_orders; INSERT INTO {schema}.raw_orders VALUES {rows}",
                config=postgres_e2e_config,
            ),
        )

        assert (
            fetch_postgres_rows(
                sql=f"SELECT id, updated_at, amount FROM {schema}.merged ORDER BY id, updated_at, amount",
                config=postgres_e2e_config,
            )
            == test_case.expected_rows
        ), second.stdout + second.stderr
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
