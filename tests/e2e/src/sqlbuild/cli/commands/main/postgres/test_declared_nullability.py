"""PostgreSQL E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    DeclaredNullabilityTestCase,
    PostgresDeclaredNameTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    run_declared_nullability_builds,
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_postgres_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    ensure_postgres_schema_ready(schema_name=schema, config=postgres_e2e_config)
    project_toml: str = build_postgres_project_toml(
        project_name="declared_nullability", schema_name=schema, config=postgres_e2e_config
    )
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized=test_case.materialized,
            contract=test_case.contract,
            builds=test_case.builds,
            project_toml=project_toml,
            types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[str, bool], ...] = tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_postgres_rows(
                sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
                f"WHERE table_schema = '{schema}' AND table_name = 'orders' ORDER BY column_name",
                config=postgres_e2e_config,
            )
        )

        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert all(fragment in output for fragment in test_case.expected_fragments), output
        assert stored == test_case.expected_nullable, output
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresDeclaredNameTestCase(
            description="a mixed-case declared name matches the column PostgreSQL folds",
            contract="",
            columns="OrderRef (type VARCHAR, nullable false), Qty (type INTEGER)",
            select="'O-1' AS OrderRef, 2 AS Qty",
            expected_nullable=(("orderref", False), ("qty", True)),
        ),
        PostgresDeclaredNameTestCase(
            description="a quoted mixed-case alias keeps its stored case",
            contract="",
            columns="OrderRef (type VARCHAR, nullable false), Qty (type INTEGER)",
            select="'O-1' AS \"OrderRef\", 2 AS Qty",
            expected_nullable=(("OrderRef", False), ("qty", True)),
        ),
        PostgresDeclaredNameTestCase(
            description="a mixed-case declared name under a contract",
            contract=", contract enforced",
            columns="OrderRef (type VARCHAR, nullable false), Qty (type INTEGER)",
            select="'O-1' AS OrderRef, 2 AS Qty",
            expected_nullable=(("orderref", False), ("qty", True)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_mixed_case_declared_names_when_building_on_postgres_then_nullability_follows(
    test_case: PostgresDeclaredNameTestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_names")
    ensure_postgres_schema_ready(schema_name=schema, config=postgres_e2e_config)
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized="table",
            contract=test_case.contract,
            builds=((test_case.columns, test_case.select),),
            project_toml=build_postgres_project_toml(
                project_name="declared_names", schema_name=schema, config=postgres_e2e_config
            ),
            types={},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[str, bool], ...] = tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_postgres_rows(
                sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
                f"WHERE table_schema = '{schema}' AND table_name = 'orders' ORDER BY column_name",
                config=postgres_e2e_config,
            )
        )

        assert result.returncode == 0, result.stdout + result.stderr
        assert stored == test_case.expected_nullable, result.stdout + result.stderr
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
