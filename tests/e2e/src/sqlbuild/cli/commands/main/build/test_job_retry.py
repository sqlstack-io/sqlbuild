"""Real-CLI coverage of a named job's `[retry]` in a local build."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    JobRetryBuildE2ETestCase,
    PythonJobRetryE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
    table_exists,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration

_EDGE_CASES: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
_RETRY_LINE: str = "Retry flaky_orders  attempt {} of 3 failed, retrying in 0s"
_BOTH_TABLES: tuple[str, ...] = ("flaky_orders", "order_totals")
_OWN_POLICY: str = (
    "retry=RetryPolicy(max_attempts={}, initial_delay_seconds=0, retry_on=ValueError)"
)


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


@pytest.mark.parametrize(
    "test_case",
    [
        PythonJobRetryE2ETestCase(
            description="an asset without its own policy takes the job's retry",
            command=("build", "--select", "job:flaky_export_job"),
            policy="",
            asset_failures=1,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=0,
            expected_runs=(2, 1),
        ),
        PythonJobRetryE2ETestCase(
            description="--no-job-settings leaves an asset without its own policy unretried",
            command=("build", "--select", "job:flaky_export_job", "--no-job-settings"),
            policy="",
            asset_failures=1,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=1,
            expected_runs=(1, 0),
        ),
        PythonJobRetryE2ETestCase(
            description="an asset's own single attempt replaces the job's retry",
            command=("build", "--select", "job:flaky_export_job"),
            policy=_OWN_POLICY.format(1),
            asset_failures=1,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=1,
            expected_runs=(1, 0),
        ),
        PythonJobRetryE2ETestCase(
            description="an asset's own policy retries it without the job's settings",
            command=("build", "--select", "job:flaky_export_job", "--no-job-settings"),
            policy=_OWN_POLICY.format(2),
            asset_failures=1,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=0,
            expected_runs=(2, 1),
        ),
        PythonJobRetryE2ETestCase(
            description="a check that raises takes the job's retry",
            command=("build", "--select", "job:flaky_export_job"),
            policy="",
            asset_failures=0,
            check_failures=1,
            check_mode="raise",
            expected_exit_code=0,
            expected_runs=(1, 2),
        ),
        PythonJobRetryE2ETestCase(
            description="a check that reports a failure is not retried",
            command=("build", "--select", "job:flaky_export_job"),
            policy="",
            asset_failures=0,
            check_failures=1,
            check_mode="fail",
            expected_exit_code=1,
            expected_runs=(1, 1),
        ),
        PythonJobRetryE2ETestCase(
            description="two jobs retrying an asset differently conflict",
            command=("plan", "--select", "job:flaky_export_job job:hourly_export_job"),
            policy="",
            asset_failures=0,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=1,
            expected_runs=(0, 0),
            expected_output=("flaky_export_job", "hourly_export_job", "[retry]"),
        ),
        PythonJobRetryE2ETestCase(
            description="two jobs retrying an asset with its own policy still conflict on its check",
            command=("plan", "--select", "job:flaky_export_job job:hourly_export_job"),
            policy=_OWN_POLICY.format(1),
            asset_failures=0,
            check_failures=0,
            check_mode="raise",
            expected_exit_code=1,
            expected_runs=(0, 0),
            expected_output=("check:flaky_export_ready", "flaky_export_job", "hourly_export_job"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_flaky_python_node_in_a_retried_job_when_building_then_its_own_policy_or_the_job_decides(
    test_case: PythonJobRetryE2ETestCase, tmp_path: Path
) -> None:
    asset_source: str = (
        (_EDGE_CASES / "flaky_export_asset.py")
        .read_text()
        .replace(
            "from sqlbuild.assets import asset\n",
            "from sqlbuild.assets import asset\nfrom sqlbuild.retries import RetryPolicy\n",
        )
        .replace("@asset()", f"@asset({test_case.policy})")
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="flaky_export",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "flaky_export"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "python/nodes/exports/flaky_export/asset.py": asset_source,
            "python/nodes/exports/flaky_export/checks.py": (
                _EDGE_CASES / "flaky_export_checks.py"
            ).read_text(),
            **duckshop_orchestration("python_job_retry"),
        },
    )
    (tmp_path / "asset_failures").write_text(str(test_case.asset_failures))
    (tmp_path / "check_failures").write_text(str(test_case.check_failures))
    (tmp_path / "check_mode").write_text(test_case.check_mode)
    (tmp_path / "asset_runs").write_text("0")
    (tmp_path / "check_runs").write_text("0")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command),
        project_dir=project_dir,
        env={"FLAKY_EXPORT_DIR": str(tmp_path)},
    )

    output: str = result.stdout + result.stderr
    runs: tuple[int, int] = (
        int((tmp_path / "asset_runs").read_text()),
        int((tmp_path / "check_runs").read_text()),
    )
    assert (result.returncode, runs) == (test_case.expected_exit_code, test_case.expected_runs), (
        output
    )
    for expected in test_case.expected_output:
        assert expected in output, output
