"""E2E tests for functions under a target whose schema template reads CTX values."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    FunctionTargetTemplateE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_FUNCTION_TARGET_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/function_target_templates"
)
_FUNCTION_TARGET_FILES: tuple[str, ...] = (
    "sql/functions/sql/is_large_order.sql",
    "sql/models/large_orders.sql",
)


@pytest.mark.parametrize(
    "test_case",
    [
        FunctionTargetTemplateE2ETestCase(
            description="the target schema reads each resource's logical schema",
            target_schema="dev_${CTX:model.schema}",
            expected_function_schema="dev_udfs",
            expected_model_schema="dev_marts",
        ),
        FunctionTargetTemplateE2ETestCase(
            description="the target schema reads the run's target",
            target_schema="${CTX:run.target}_${CTX:model.schema}",
            expected_function_schema="dev_udfs",
            expected_model_schema="dev_marts",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_ctx_target_schema_when_building_a_function_then_it_lands_in_its_schema(
    test_case: FunctionTargetTemplateE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="function_target_template",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "function_target_template"\n'
                'adapter = "duckdb"\n'
                'default_target = "dev"\n\n'
                "[targets.dev]\n"
                f'schema = "{test_case.target_schema}"\n'
                "[targets.dev.connection]\n"
                'database = "warehouse.duckdb"\n\n'
                '[defaults]\nmaterialized = "table"\nschema = "marts"\nfunction_schema = "udfs"\n'
            ),
            **{
                relative: (_FUNCTION_TARGET_FIXTURE / relative).read_text(encoding="utf-8")
                for relative in _FUNCTION_TARGET_FILES
            },
        },
    )
    db_path: Path = project_dir / "warehouse.duckdb"

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT DISTINCT schema_name FROM duckdb_functions() "
        "WHERE function_name = 'is_large_order'",
    ) == [(test_case.expected_function_schema,)]
    assert query_duckdb(
        db_path=db_path,
        sql=f"SELECT is_large FROM {test_case.expected_model_schema}.large_orders",
    ) == [(True,)]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
