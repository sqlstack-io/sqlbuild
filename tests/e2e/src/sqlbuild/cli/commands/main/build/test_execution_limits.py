"""E2E coverage for target-scoped build execution limits."""

from __future__ import annotations

import json
import subprocess
import time
from pathlib import Path

import pytest

from sqlbuild.executor.run.constants import POST_RUN_DEADLINE_GRACE_SECONDS
from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ExecutionLimitBuildE2ETestCase,
    SlowPostRunDeadlineE2ETestCase,
    StuckAssetDeadlineE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
    table_exists,
)

_BUILD_LIMIT: str = "5s"
# The limit, the five seconds a stopping build waits for running assets, and process start-up.
_FAILS_WITHIN_SECONDS: float = 30.0
_STUCK_EXPORT: str = """\
import time

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(description="Exports orders, far slower than the build allows.", depends_on=model("orders"))
def export_orders(ctx):
    time.sleep(300)
"""


_RECORD_BOUND_HOOK: str = """\
from sqlbuild.hooks import hook
from sqlbuild.runtime.execution_limits.main.current_execution_deadline import (
    current_execution_deadline,
)


@hook
def record_bound(ctx):
    \"\"\"Record how long this hook's statements may still run.\"\"\"
    deadline = current_execution_deadline()
    bound = "NULL" if deadline is None else deadline.remaining_seconds
    ctx.execute_sql(f"INSERT INTO hook_bound VALUES ({bound})")
"""


_ODD_NAME_HOOK: str = """\
from sqlbuild.hooks import hook


@hook
def fail_on_odd_name(ctx):
    \"\"\"Fail with a file name that was not valid UTF-8, as os.listdir returns it.\"\"\"
    raise RuntimeError("couldn't export to orders_\\udcff.csv")
"""


_SLOW_POST_RUN_HOOK: str = """\
import time

from sqlbuild.hooks import hook


@hook
def slow_record(ctx):
    \"\"\"Record the outcome after outlasting the build limit.\"\"\"
    time.sleep(8)
    ctx.execute_sql(f"INSERT INTO hook_log VALUES ({ctx.run_failed})")
"""


@pytest.mark.parametrize(
    "test_case",
    [
        ExecutionLimitBuildE2ETestCase(
            description="project limit blocks expanded build before mutation",
            expected_exit_code=1,
            expected_tables=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_target_model_limit_when_building_then_effective_policy_controls_execution(
    tmp_path: Path,
    test_case: ExecutionLimitBuildE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="execution_limit_build",
        repo_files={
            "sqlbuild_project.toml": """
name = "execution_limit_build"
adapter = "duckdb"
default_target = "dev"

[connection]
database = "warehouse.duckdb"

[targets.dev]
schema = "main"

[targets.dev.execution_limits]
max_models = 1
remediation = "Automated tools must request approval before changing this policy."
""".strip(),
            "sql/models/orders.sql": "MODEL (description 'Test model orders.', materialized table);\n\nSELECT 1 AS id\n",
            "sql/models/order_items.sql": "MODEL (description 'Test model order_items.', materialized table);\n\nSELECT 1 AS id\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == test_case.expected_exit_code, output
    assert "C413" in output
    assert "Selected models: 2" in output
    assert "Maximum models:  1" in output
    assert "No warehouse changes were made." in output
    assert "Automated tools must request approval before changing this policy." in output
    database_path: Path = project_dir / "warehouse.duckdb"
    assert table_exists(db_path=database_path, table_name="orders") is test_case.expected_tables
    assert (
        table_exists(db_path=database_path, table_name="order_items") is test_case.expected_tables
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ExecutionLimitBuildE2ETestCase(
            description="local limit override permits intentional expanded build",
            expected_exit_code=0,
            expected_tables=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_local_model_limit_override_when_building_then_local_policy_is_applied(
    tmp_path: Path,
    test_case: ExecutionLimitBuildE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="local_execution_limit_build",
        repo_files={
            "sqlbuild_project.toml": """
name = "local_execution_limit_build"
adapter = "duckdb"
default_target = "dev"

[connection]
database = "warehouse.duckdb"

[targets.dev]
schema = "main"

[targets.dev.execution_limits]
max_models = 1
""".strip(),
            "sqlbuild_local.toml": """
[targets.dev.execution_limits]
max_models = 2
""".strip(),
            "sql/models/orders.sql": "MODEL (description 'Test model orders.', materialized table);\n\nSELECT 1 AS id\n",
            "sql/models/order_items.sql": "MODEL (description 'Test model order_items.', materialized table);\n\nSELECT 1 AS id\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    database_path: Path = project_dir / "warehouse.duckdb"
    assert table_exists(db_path=database_path, table_name="orders") is test_case.expected_tables
    assert (
        table_exists(db_path=database_path, table_name="order_items") is test_case.expected_tables
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StuckAssetDeadlineE2ETestCase(
            description="one node at a time",
            concurrency=1,
            expected_error_code="C414",
            failing_post_run='inline_sql("SELECT * FROM missing_relation")',
            hook_files=(),
        ),
        StuckAssetDeadlineE2ETestCase(
            description="two nodes at once",
            concurrency=2,
            expected_error_code="C414",
            failing_post_run='inline_sql("SELECT * FROM missing_relation")',
            hook_files=(),
        ),
        StuckAssetDeadlineE2ETestCase(
            description="post_run error text that is not valid UTF-8",
            concurrency=1,
            expected_error_code="C414",
            failing_post_run='python("fail_on_odd_name")',
            hook_files=(("sql/hooks/python/fail_on_odd_name.py", _ODD_NAME_HOOK),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_asset_that_outlasts_the_build_limit_when_building_then_the_build_fails_at_the_limit(
    tmp_path: Path,
    test_case: StuckAssetDeadlineE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="stuck_asset_limit",
        repo_files={
            "sqlbuild_project.toml": f"""
name = "stuck_asset_limit"
adapter = "duckdb"
default_target = "dev"

[connection]
database = "warehouse.duckdb"

[targets.dev]
schema = "main"

[targets.dev.execution_limits]
max_duration = "{_BUILD_LIMIT}"

[hooks]
pre_run = [
  'inline_sql("CREATE TABLE IF NOT EXISTS hook_log (failed BOOLEAN)")',
  'inline_sql("CREATE TABLE IF NOT EXISTS hook_bound (seconds DOUBLE)")',
]
post_run = [
  'inline_sql("INSERT INTO hook_log VALUES (__run_failed())")',
  'python("record_bound")',
  '{test_case.failing_post_run}',
]
""".strip(),
            "sql/models/orders.sql": "MODEL (description 'Orders.', materialized table);\n\nSELECT 1 AS id\n",
            "python/nodes/assets/export_orders/asset.py": _STUCK_EXPORT,
            "sql/hooks/python/record_bound.py": _RECORD_BOUND_HOOK,
            **dict(test_case.hook_files),
        },
    )

    started: float = time.monotonic()
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--concurrency", str(test_case.concurrency)),
        project_dir=project_dir,
    )
    elapsed: float = time.monotonic() - started
    output: str = result.stdout + result.stderr

    # The asset sleeps far past the limit, so only the limit can end the build this soon.
    assert (result.returncode, test_case.expected_error_code in output) == (1, True), output
    assert elapsed < _FAILS_WITHIN_SECONDS, (elapsed, output)
    assert "Stopped waiting for export_orders" in output, output
    assert table_exists(db_path=project_dir / "warehouse.duckdb", table_name="orders"), output
    # The limit stops the build, not its post_run hooks, which still record the failure.
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb", sql="SELECT failed FROM hook_log"
    ) == [(True,)], output
    # Its statements still stop within the grace after the limit, so a lost worker's hook ends
    # before the server lets another run write what this one claimed.
    bounds: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "warehouse.duckdb", sql="SELECT seconds FROM hook_bound"
    )
    assert len(bounds) == 1 and isinstance(bounds[0][0], float), (bounds, output)
    assert 0 < bounds[0][0] <= POST_RUN_DEADLINE_GRACE_SECONDS, (bounds, output)
    assert "post_run failed:" in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        SlowPostRunDeadlineE2ETestCase(
            description="a passing build whose post_run hook outlasts the limit",
            expected_status="failed",
            expected_error_code="C414",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_post_run_hook_that_outlasts_the_build_limit_when_building_then_the_build_fails(
    tmp_path: Path,
    test_case: SlowPostRunDeadlineE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="slow_post_run",
        repo_files={
            "sqlbuild_project.toml": f"""
name = "slow_post_run"
adapter = "duckdb"
default_target = "dev"

[connection]
database = "warehouse.duckdb"

[targets.dev]
schema = "main"

[targets.dev.execution_limits]
max_duration = "{_BUILD_LIMIT}"

[hooks]
pre_run = ['inline_sql("CREATE TABLE IF NOT EXISTS hook_log (failed BOOLEAN)")']
post_run = ['python("slow_record")']
""".strip(),
            "sql/models/orders.sql": "MODEL (description 'Orders.', materialized table);\n\nSELECT 1 AS id\n",
            "sql/hooks/python/slow_record.py": _SLOW_POST_RUN_HOOK,
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--json"), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr

    # Only a build that finished its nodes reaches post_run; the hook then runs out of time.
    assert table_exists(db_path=project_dir / "warehouse.duckdb", table_name="orders"), output
    assert (result.returncode, json.loads(result.stdout)["status"]) == (
        1,
        test_case.expected_status,
    ), output
    assert test_case.expected_error_code in output, output
