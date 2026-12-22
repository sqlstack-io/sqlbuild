"""E2E coverage: numeric vars render as plain decimals, so Postgres reads them as numerics."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    NumericProjectVarE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    NUMERIC_VARS_MODEL,
    NUMERIC_VARS_TOML,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        NumericProjectVarE2ETestCase(
            description="defaults below 1e-4 and above 1e16 build as numerics",
            vars_args=(),
            expected_columns=(
                ("tiny", "numeric", Decimal("0.000001")),
                ("huge", "numeric", Decimal("100000000000000000.0")),
                ("whole", "integer", 3),
            ),
        ),
        NumericProjectVarE2ETestCase(
            description="--vars overrides build as numerics",
            vars_args=("--vars", "tiny=0.0000002", "--vars", "huge=2.5e17"),
            expected_columns=(
                ("tiny", "numeric", Decimal("0.0000002")),
                ("huge", "numeric", Decimal("250000000000000000.0")),
                ("whole", "integer", 3),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_numeric_vars_when_building_on_postgres_then_columns_are_numerics(
    test_case: NumericProjectVarE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_numeric_vars")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="var_values",
        repo_files={
            "sqlbuild_project.toml": build_postgres_project_toml(
                project_name="var_values", schema_name=schema_name, config=postgres_e2e_config
            )
            + NUMERIC_VARS_TOML,
            NUMERIC_VARS_MODEL[0]: NUMERIC_VARS_MODEL[1],
        },
    )
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)

    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", *test_case.vars_args), project_dir=project_dir
        )
        types: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                "SELECT column_name, data_type FROM information_schema.columns "
                f"WHERE table_schema = '{schema_name}' AND table_name = 'var_values' "
                "ORDER BY ordinal_position"
            ),
        )
        values: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=f'SELECT tiny, huge, whole FROM "{schema_name}".var_values',
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)

    assert result.returncode == 0, result.stdout + result.stderr
    assert types == tuple((column, kind) for column, kind, _ in test_case.expected_columns)
    assert values == (tuple(value for _, _, value in test_case.expected_columns),)
