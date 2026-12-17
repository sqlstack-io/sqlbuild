"""SQL Server E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    DeclaredNullabilityTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    fetch_sqlserver_rows,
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
def test_given_declared_columns_when_building_on_sqlserver_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    project_toml: str = build_sqlserver_project_toml(
        project_name="declared_nullability", schema_name=schema, config=config
    )
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized=test_case.materialized,
            contract=test_case.contract,
            builds=test_case.builds,
            project_toml=project_toml,
            types={"int": "INT", "big": "BIGINT", "text": "NVARCHAR"},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[str, bool], ...] = tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_sqlserver_rows(
                sql="SELECT name, is_nullable FROM sys.columns "
                f"WHERE object_id = OBJECT_ID(N'[{schema}].[orders]') ORDER BY name",
                config=config,
            )
        )

        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert all(fragment in output for fragment in test_case.expected_fragments), output
        assert stored == test_case.expected_nullable, output
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
