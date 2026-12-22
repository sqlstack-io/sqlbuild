"""A Postgres seed with reserved-word, spaced and mixed-case columns loads and reads back."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresSeedColumnNamesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.main.seed.helpers import (
    SEED_COLUMN_NAME_ROWS,
    seed_column_name_files,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSeedColumnNamesE2ETestCase(
            "keyword, spaced and mixed-case headers", SEED_COLUMN_NAME_ROWS
        )
    ],
    ids=lambda case: case.description,
)
def test_given_seed_columns_named_like_keywords_or_with_spaces_when_building_on_postgres_then_models_read_them(
    test_case: PostgresSeedColumnNamesE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_seed_columns")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="seed_column_names",
        repo_files={
            "sqlbuild_project.toml": build_postgres_project_toml(
                project_name="seed_column_names",
                schema_name=schema_name,
                config=postgres_e2e_config,
            ),
            **seed_column_name_files(),
        },
    )
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)

    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                "SELECT payment_id, authorization_code, order_note, payment_ref, stage "
                f'FROM "{schema_name}".payment_notes ORDER BY payment_id'
            ),
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)

    assert result.returncode == 0, result.stdout + result.stderr
    assert rows == test_case.expected_rows
