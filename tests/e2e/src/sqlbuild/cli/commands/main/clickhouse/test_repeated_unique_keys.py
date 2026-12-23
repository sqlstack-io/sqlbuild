"""ClickHouse E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    RepeatedUniqueKeyTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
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
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_on_clickhouse_then_it_follows_its_setting(
    test_case: RepeatedUniqueKeyTestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    try:
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"CREATE TABLE {schema}.raw_orders (id Nullable(Int32), "
                "loaded_at Nullable(Int32), updated_at Nullable(Int32), amount Nullable(Int32)) "
                "ENGINE = MergeTree ORDER BY tuple()",
            ),
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="repeated_keys",
            repo_files=repeated_key_project_files(
                strategy=test_case.strategy,
                project_toml=build_clickhouse_project_toml(
                    project_name="repeated_keys", schema_name=schema, config=clickhouse_e2e_config
                ),
                source_schema=schema,
            ),
        )

        second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
            rows=(test_case.initial_rows, test_case.loaded_rows),
            second_command=test_case.second_command,
            expected=(test_case.expected_second_exit_code, test_case.expected_fragments),
            project_dir=project_dir,
            load=lambda rows: execute_clickhouse_sql(
                config=clickhouse_e2e_config,
                statements=(
                    f"TRUNCATE TABLE {schema}.raw_orders",
                    f"INSERT INTO {schema}.raw_orders VALUES {rows}",
                ),
            ),
        )

        assert (
            fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=f"SELECT id, updated_at, amount FROM {schema}.merged "
                "ORDER BY id, updated_at, amount",
            )
            == test_case.expected_rows
        ), second.stdout + second.stderr
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
