"""CLI e2e coverage: two resources that write one relation on any target stop the compile."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    DuplicateRelationTestCase,
    SkippedTargetClashTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/duplicate_relations"
_DATABASE: str = "warehouse.duckdb"
_EXTRA_ORDERS: str = "sql/models/extra/extra_orders.sql"
_OTHER_ORDERS: str = "sql/models/other/other_orders.sql"
_ORDER_CODE_LOOKUP: str = "sql/models/extra/order_code_lookup.sql"
_QUOTED_ORDERS: str = "sql/models/extra/quoted_orders.sql"
_RETIRED_ORDERS: str = "sql/models/other/retired_orders.sql"
_TARGET_ORDERS: str = "sql/models/other/target_orders.sql"
_ORDER_CODES: tuple[str, ...] = ("sql/seeds/order_codes.csv", "sql/seeds/order_codes.yml")
_PROD_CLASH_ERROR: str = (
    "error[S106]: Target 'prod' writes model 'extra_orders' and model 'target_orders' to the "
    "same relation 'analytics.shared_orders'"
)


@pytest.mark.parametrize(
    "test_case",
    (
        DuplicateRelationTestCase(
            description="the dev target's literal schema puts two aliased models on one relation",
            targets_toml='[targets.dev]\nschema = "dev"\n\n[targets.prod]\nschema = "preserve"\n',
            fixture_files=(_EXTRA_ORDERS, _OTHER_ORDERS),
            expected_exit_code=1,
            expected_error=(
                "error[S106]: Target 'dev' writes model 'extra_orders' and model 'other_orders' "
                "to the same relation 'dev.shared_orders', so one would overwrite the "
                "other. Set a different alias on one of them."
            ),
        ),
        DuplicateRelationTestCase(
            description="a clash only on prod stops a dev compile",
            targets_toml=(
                '[targets.dev]\nschema = "preserve"\n\n[targets.prod]\nschema = "analytics"\n'
            ),
            fixture_files=(_EXTRA_ORDERS, _OTHER_ORDERS),
            expected_exit_code=1,
            expected_error=(
                "error[S106]: Target 'prod' writes model 'extra_orders' and model 'other_orders' "
                "to the same relation 'analytics.shared_orders'"
            ),
        ),
        DuplicateRelationTestCase(
            description="a quoted mixed-case alias beside the same bare alias in one schema",
            targets_toml='[targets.dev]\nschema = "preserve"\n',
            fixture_files=(_EXTRA_ORDERS, _QUOTED_ORDERS),
            expected_exit_code=1,
            expected_error=(
                "error[S106]: Target 'dev' writes model 'extra_orders' to extra.shared_orders "
                "and model 'quoted_orders' to extra.\"Shared_Orders\", names that differ only "
                "in case or quotes."
            ),
        ),
        DuplicateRelationTestCase(
            description="a model aliased to a seed's name in the seed's schema",
            targets_toml='[targets.dev]\nschema = "preserve"\n',
            fixture_files=(_ORDER_CODE_LOOKUP, *_ORDER_CODES),
            expected_exit_code=1,
            expected_error=(
                "error[S106]: Target 'dev' writes model 'order_code_lookup' and seed "
                "'order_codes' to the same relation 'extra.order_codes'"
            ),
        ),
        DuplicateRelationTestCase(
            description="a disabled model on the shared alias writes nothing, so it does not clash",
            targets_toml='[targets.dev]\nschema = "dev"\n',
            fixture_files=(_EXTRA_ORDERS, _RETIRED_ORDERS),
            expected_exit_code=0,
            expected_error="",
            expected_rows={"SELECT order_id FROM dev.shared_orders": [(1,)]},
        ),
        DuplicateRelationTestCase(
            description="a target that sets another alias through its vars is left to its own compile",
            targets_toml=(
                '[vars]\ntarget_orders_alias = "shared_orders"\n\n'
                '[targets.dev]\nschema = "preserve"\n\n'
                '[targets.prod]\nschema = "analytics"\n\n'
                '[targets.prod.vars]\ntarget_orders_alias = "target_orders"\n'
            ),
            fixture_files=(_EXTRA_ORDERS, _TARGET_ORDERS),
            expected_exit_code=0,
            expected_error="",
            expected_rows={
                "SELECT order_id FROM extra.shared_orders": [(1,)],
                "SELECT order_id FROM other.shared_orders": [(4,)],
            },
        ),
        DuplicateRelationTestCase(
            description="a target whose own env file sets another alias is left to its own compile",
            targets_toml=(
                '[targets.dev]\nschema = "preserve"\nenv_file = "dev.env"\n\n'
                '[targets.prod]\nschema = "analytics"\nenv_file = "prod.env"\n'
            ),
            fixture_files=(_EXTRA_ORDERS, _TARGET_ORDERS),
            replacements={_TARGET_ORDERS: ("${target_orders_alias}", "${ENV:ORDERS_ALIAS}")},
            extra_files={
                "dev.env": "ORDERS_ALIAS=shared_orders\n",
                "prod.env": "ORDERS_ALIAS=target_orders\n",
            },
            expected_exit_code=0,
            expected_error="",
            expected_rows={
                "SELECT order_id FROM extra.shared_orders": [(1,)],
                "SELECT order_id FROM other.shared_orders": [(4,)],
            },
        ),
        DuplicateRelationTestCase(
            description="a target schema template of model context is left to its own compile",
            targets_toml=(
                '[targets.dev]\nschema = "preserve"\n\n[targets.prod]\n'
                "schema = \"${coalesce(CTX:model.schema, 'analytics')}\"\n"
            ),
            fixture_files=(_EXTRA_ORDERS, _OTHER_ORDERS),
            expected_exit_code=0,
            expected_error="",
            expected_rows={
                "SELECT order_id FROM extra.shared_orders": [(1,)],
                "SELECT order_id FROM other.shared_orders": [(2,)],
            },
        ),
        DuplicateRelationTestCase(
            description="distinct aliases build both models on every target",
            targets_toml='[targets.dev]\nschema = "dev"\n\n[targets.prod]\nschema = "analytics"\n',
            fixture_files=(_EXTRA_ORDERS, _OTHER_ORDERS, _ORDER_CODE_LOOKUP, *_ORDER_CODES),
            replacements={
                _OTHER_ORDERS: ("alias shared_orders", "alias other_orders"),
                _ORDER_CODE_LOOKUP: ("alias order_codes", "alias order_code_lookup"),
            },
            expected_exit_code=0,
            expected_error="",
            expected_rows={
                "SELECT order_id FROM dev.shared_orders": [(1,)],
                "SELECT order_id FROM dev.other_orders": [(2,)],
                "SELECT order_code FROM dev.order_code_lookup": [("A",)],
                "SELECT order_code FROM dev.order_codes": [("B",)],
            },
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_resources_on_one_relation_when_building_then_compile_refuses_them(
    test_case: DuplicateRelationTestCase, tmp_path: Path
) -> None:
    files: dict[str, str] = {}
    for relative in test_case.fixture_files:
        old, new = test_case.replacements.get(relative, ("", ""))
        files[relative] = (_FIXTURE / relative).read_text(encoding="utf-8").replace(old, new)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="duplicate_relations",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "duplicate_relations"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                f'[connection]\ndatabase = "{_DATABASE}"\n\n{test_case.targets_toml}'
            ),
            **files,
            **test_case.extra_files,
        },
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    for result in (compiled, built):
        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert test_case.expected_error in result.stderr, output
    assert (project_dir / _DATABASE).exists() == (test_case.expected_exit_code == 0)
    for sql, rows in test_case.expected_rows.items():
        assert query_duckdb(db_path=project_dir / _DATABASE, sql=sql) == rows, sql


@pytest.mark.parametrize(
    "test_case",
    (
        SkippedTargetClashTestCase(
            description="a prod target var",
            targets_toml=(
                '[vars]\ntarget_orders_alias = "target_orders"\n\n'
                '[targets.dev]\nschema = "preserve"\n\n'
                '[targets.prod]\nschema = "analytics"\n\n'
                '[targets.prod.vars]\ntarget_orders_alias = "shared_orders"\n'
            ),
            alias_template="${target_orders_alias}",
            expected_error=_PROD_CLASH_ERROR,
        ),
        SkippedTargetClashTestCase(
            description="a prod env file",
            targets_toml=(
                '[targets.dev]\nschema = "preserve"\nenv_file = "dev.env"\n\n'
                '[targets.prod]\nschema = "analytics"\nenv_file = "prod.env"\n'
            ),
            alias_template="${ENV:ORDERS_ALIAS}",
            extra_files={
                "dev.env": "ORDERS_ALIAS=target_orders\n",
                "prod.env": "ORDERS_ALIAS=shared_orders\n",
            },
            expected_error=_PROD_CLASH_ERROR,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_clash_only_on_a_skipped_target_when_using_that_target_then_it_writes_nothing(
    test_case: SkippedTargetClashTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="duplicate_relations",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "duplicate_relations"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                f'[connection]\ndatabase = "{_DATABASE}"\n\n{test_case.targets_toml}'
            ),
            _EXTRA_ORDERS: (_FIXTURE / _EXTRA_ORDERS).read_text(encoding="utf-8"),
            _TARGET_ORDERS: (_FIXTURE / _TARGET_ORDERS)
            .read_text(encoding="utf-8")
            .replace("${target_orders_alias}", test_case.alias_template),
            **test_case.extra_files,
        },
    )

    dev_compile: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )
    prod_runs: tuple[subprocess.CompletedProcess[str], ...] = tuple(
        run_sqb(command=("--no-color", command, "--target", "prod"), project_dir=project_dir)
        for command in ("compile", "build")
    )

    assert dev_compile.returncode == 0, dev_compile.stdout + dev_compile.stderr
    for result in prod_runs:
        assert result.returncode == 1, result.stdout + result.stderr
        assert test_case.expected_error in result.stderr, result.stdout + result.stderr
    assert not (project_dir / _DATABASE).exists()


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
