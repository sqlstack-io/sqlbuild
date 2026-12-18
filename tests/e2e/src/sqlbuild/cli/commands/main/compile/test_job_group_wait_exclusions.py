"""E2E coverage for `wait_for` exclusions: compile refuses those publication refuses, then passes once fixed."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    JobGroupAcceptedExclusionCase,
    JobGroupWaitExclusionCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import (
    HELD_MEMBER_MODELS,
    duckshop_orchestration,
)

_MARTS_READING_STAGING: str = (
    "MODEL (description 'Typed orders.', tags [marts]);\n"
    'SELECT order_id FROM __ref("stg_orders")\n'
)
_STOCK_READING_STAGING: str = (
    "MODEL (description 'Stock levels.', tags [inventory]);\n"
    'SELECT order_id FROM __ref("stg_orders")\n'
)
_LAYERED_GROUP: str = "orchestration/job_groups/layered_orders_job_group.toml"
_FUNCTIONS_GROUP: str = "orchestration/job_groups/functions_first_job_group.toml"
_FUNCTION_MODELS: dict[str, str] = {
    "sql/functions/sql/order_cents.sql": (
        "FUNCTION (description 'Amount in cents.', arguments (amount INTEGER), returns INTEGER);\n"
        "SELECT amount * 100\n"
    ),
    "sql/models/stg_orders.sql": (
        "MODEL (description 'Staged orders.', tags [staging]);\n"
        "SELECT CAST(1 AS INTEGER) AS order_id, CAST(5 AS INTEGER) AS cents\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Typed orders.', tags [marts]);\n"
        'SELECT order_id, __udf("order_cents")(cents) AS cents FROM __ref("stg_orders")\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        JobGroupWaitExclusionCase(
            description="a member excludes a member it reads nothing from",
            fixture="held_member",
            files={**HELD_MEMBER_MODELS, "sql/models/orders.sql": _MARTS_READING_STAGING},
            expected_message=(
                "group held_orders_job_group: marts_layer_job excludes inventory_layer_job in "
                "wait_for, but reads nothing inventory_layer_job builds; remove it from the list"
            ),
            fixed_path="sql/models/orders.sql",
            fixed_text=HELD_MEMBER_MODELS["sql/models/orders.sql"],
        ),
        JobGroupWaitExclusionCase(
            description="a member excludes a member it still waits for through another",
            fixture="excluded_wait_through_member",
            files={**HELD_MEMBER_MODELS, "sql/models/stock.sql": _STOCK_READING_STAGING},
            expected_message=(
                "group layered_orders_job_group: marts_layer_job excludes staging_layer_job in "
                "wait_for, but still waits for it through the members it does wait for; exclude "
                "those too or keep waiting for staging_layer_job"
            ),
            fixed_path=_LAYERED_GROUP,
            fixed_text=(
                'name = "layered_orders_job_group"\n'
                'description = "Build staging, then inventory, then marts."\n'
                'jobs = ["inventory_layer_job", "marts_layer_job", "staging_layer_job"]\n'
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_wait_for_exclusion_publication_refuses_when_compiling_then_compile_fails_until_fixed(
    tmp_path: Path,
    test_case: JobGroupWaitExclusionCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="wait_exclusions",
        repo_files={
            "sqlbuild_project.toml": 'name = "wait_exclusions"\nadapter = "duckdb"\n',
            **test_case.files,
            **duckshop_orchestration(test_case.fixture),
        },
    )

    failed: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile",), project_dir=project_dir
    )

    assert failed.returncode == 1, failed.stdout + failed.stderr
    assert "error[D017]" in failed.stderr, failed.stderr
    assert test_case.expected_message in " ".join(failed.stderr.split()), failed.stderr

    (project_dir / test_case.fixed_path).write_text(test_case.fixed_text, encoding="utf-8")
    fixed: subprocess.CompletedProcess[str] = run_sqb(command=("compile",), project_dir=project_dir)

    assert fixed.returncode == 0, fixed.stdout + fixed.stderr
    assert "D017" not in fixed.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        JobGroupAcceptedExclusionCase(
            description="with functions off, a member excludes the member that creates its function",
            fixture="functions_job_layers",
            files={
                "sqlbuild_project.toml": (
                    'name = "wait_exclusions"\nadapter = "duckdb"\n\n'
                    "[settings]\nbuild_functions = false\n"
                ),
                **_FUNCTION_MODELS,
            },
            group_path=_FUNCTIONS_GROUP,
            group_text=(
                'name = "functions_first_job_group"\n'
                'description = "Create functions, then build marts."\n'
                'jobs = ["marts_layer_job", "functions_layer_job"]\n\n'
                "[dependencies.marts_layer_job]\n"
                'wait_for = { exclude = ["functions_layer_job"] }\n'
            ),
            expected_exit_code=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_wait_for_exclusion_publication_accepts_when_compiling_then_compile_passes(
    tmp_path: Path,
    test_case: JobGroupAcceptedExclusionCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="accepted_wait_exclusions",
        repo_files={
            **test_case.files,
            **duckshop_orchestration(test_case.fixture),
            test_case.group_path: test_case.group_text,
        },
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile",), project_dir=project_dir
    )

    assert compiled.returncode == test_case.expected_exit_code, compiled.stdout + compiled.stderr
    assert "D017" not in compiled.stderr, compiled.stderr
