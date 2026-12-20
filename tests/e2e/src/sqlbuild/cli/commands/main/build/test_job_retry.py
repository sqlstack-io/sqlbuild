"""Real-CLI coverage of a named job's `[retry]` in a local build."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import JobRetryBuildE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
    table_exists,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration

_EDGE_CASES: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
_RETRY_LINE: str = "Retry flaky_orders  attempt {} of 3 failed, retrying in 0s"
_BOTH_TABLES: tuple[str, ...] = ("flaky_orders", "order_totals")


@pytest.mark.parametrize(
    "test_case",
    [
        JobRetryBuildE2ETestCase(
            description="a job named by job: reruns its failed node, then builds its dependents",
            command=("build", "--select", "job:flaky_orders_job"),
            failures=1,
            expected_exit_code=0,
            expected_attempts=2,
            expected_retry_lines=(_RETRY_LINE.format(1),),
            expected_built=(True, True),
        ),
        JobRetryBuildE2ETestCase(
            description="a job group naming the job applies its retry",
            command=("build", "--select", "job_group:flaky_orders_job_group"),
            failures=1,
            expected_exit_code=0,
            expected_attempts=2,
            expected_retry_lines=(_RETRY_LINE.format(1),),
            expected_built=(True, True),
        ),
        JobRetryBuildE2ETestCase(
            description="a node still failing on its last attempt fails the build",
            command=("build", "--select", "job:flaky_orders_job"),
            failures=5,
            expected_exit_code=1,
            expected_attempts=3,
            expected_retry_lines=(_RETRY_LINE.format(1), _RETRY_LINE.format(2)),
            expected_built=(False, False),
        ),
        JobRetryBuildE2ETestCase(
            description="selecting the job's nodes by name applies no retry",
            command=("build", "--select", "flaky_orders order_totals"),
            failures=1,
            expected_exit_code=1,
            expected_attempts=1,
            expected_retry_lines=(),
            expected_built=(False, False),
        ),
        JobRetryBuildE2ETestCase(
            description="--no-job-settings ignores the job's retry",
            command=("build", "--select", "job:flaky_orders_job", "--no-job-settings"),
            failures=1,
            expected_exit_code=1,
            expected_attempts=1,
            expected_retry_lines=(),
            expected_built=(False, False),
        ),
        JobRetryBuildE2ETestCase(
            description="a node failing after it wrote its table isn't retried",
            command=("build", "--select", "job:flaky_orders_job"),
            failures=1,
            expected_exit_code=1,
            expected_attempts=1,
            expected_retry_lines=(),
            expected_built=(True, False),
            hooks="post_hooks",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_flaky_job_node_when_building_then_its_retry_policy_decides_the_reruns(
    test_case: JobRetryBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="flaky_orders",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "flaky_orders"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/hooks/python/flaky_orders_hook.py": (
                _EDGE_CASES / "flaky_orders_hook.py"
            ).read_text(),
            "sql/models/flaky_orders.sql": (
                "MODEL (description 'Orders whose first builds fail.', materialized table,\n"
                f'  {test_case.hooks} [python("fail_first_runs")]);\n'
                "SELECT 1 AS order_id\n"
            ),
            "sql/models/order_totals.sql": (
                "MODEL (description 'Totals of the flaky orders.', materialized table);\n"
                'SELECT count(*) AS order_count FROM __ref("flaky_orders")\n'
            ),
            **duckshop_orchestration("local_job_retry"),
        },
    )
    (tmp_path / "failures").write_text(str(test_case.failures))

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command),
        project_dir=project_dir,
        env={"FLAKY_ORDERS_DIR": str(tmp_path)},
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert int((tmp_path / "runs").read_text()) == test_case.expected_attempts, output
    retry_lines: list[str] = re.findall(r"^\s*(Retry .*)$", output, flags=re.MULTILINE)
    assert len(retry_lines) == len(test_case.expected_retry_lines), output
    run: int
    expected: str
    actual: str
    for run, (expected, actual) in enumerate(
        zip(test_case.expected_retry_lines, retry_lines, strict=True), start=1
    ):
        assert actual.startswith(expected), output
        assert f"warehouse unavailable on run {run}" in actual, output
    database: Path = project_dir / "warehouse.duckdb"
    assert (
        tuple(table_exists(db_path=database, table_name=table) for table in _BOTH_TABLES)
        == test_case.expected_built
    ), output
