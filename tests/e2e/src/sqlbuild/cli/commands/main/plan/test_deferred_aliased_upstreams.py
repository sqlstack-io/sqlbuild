"""E2E coverage for deferring to an aliased upstream whose name another deferred table shares."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import (
    DeferredAliasedUpstreamE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_DATABASE: str = "warehouse.duckdb"
_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/deferred_aliases"
_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "aliased_items"\nadapter = "duckdb"\n\n'
        f'[connection]\ndatabase = "{_DATABASE}"\n\n'
        '[targets.prod]\nschema = "preserve"\n\n'
        '[targets.compare]\nschema = "cmp_${CTX:model.schema}"\n'
    ),
    **{
        str(path.relative_to(_FIXTURE)): path.read_text(encoding="utf-8")
        for path in sorted(_FIXTURE.glob("sql/models/*.sql"))
    },
}
_DEFERRED_SELECTION: tuple[str, ...] = (
    "--target",
    "compare",
    "--defer-to",
    "prod",
    "--select",
    "staging_items",
)
_STAGED_ITEMS: str = (
    "CREATE SCHEMA main_staging; CREATE TABLE main_staging.items AS SELECT 100 AS id;"
)


@pytest.mark.parametrize(
    "test_case",
    [
        DeferredAliasedUpstreamE2ETestCase(
            description="the downstream's own prod table shares the upstream's alias",
            prod_sql=(
                "CREATE SCHEMA main_raw; "
                "CREATE TABLE main_raw.items AS SELECT * FROM (VALUES (1), (2), (5)) AS v(id); "
                + _STAGED_ITEMS
            ),
            expected_ids=(2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_aliased_upstream_in_prod_when_deferring_then_plans_and_reads_it(
    test_case: DeferredAliasedUpstreamE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="aliased_items", repo_files=_PROJECT_FILES
    )
    execute_duckdb(db_path=project_dir / _DATABASE, sql=test_case.prod_sql)

    planned: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", *_DEFERRED_SELECTION), project_dir=project_dir
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *_DEFERRED_SELECTION), project_dir=project_dir
    )

    assert planned.returncode == 0, planned.stdout + planned.stderr
    assert built.returncode == 0, built.stdout + built.stderr
    assert query_duckdb(
        db_path=project_dir / _DATABASE, sql="SELECT id FROM cmp_main_staging.items ORDER BY id"
    ) == [(item_id,) for item_id in test_case.expected_ids]


@pytest.mark.parametrize(
    "test_case",
    [
        DeferredAliasedUpstreamE2ETestCase(
            description="only the downstream's prod table exists",
            prod_sql=_STAGED_ITEMS,
            expected_output_fragments=(
                "error[S301]: 1 upstream model this build reads doesn't exist in target 'prod'",
                "raw_items",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_aliased_upstream_missing_from_prod_when_deferring_then_plan_names_it(
    test_case: DeferredAliasedUpstreamE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="aliased_items", repo_files=_PROJECT_FILES
    )
    execute_duckdb(db_path=project_dir / _DATABASE, sql=test_case.prod_sql)

    planned: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", *_DEFERRED_SELECTION), project_dir=project_dir
    )

    output: str = planned.stdout + planned.stderr
    assert planned.returncode == 1, output
    assert all(fragment in output for fragment in test_case.expected_output_fragments), output


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
