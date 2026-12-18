"""Run hooks on DuckDB."""

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.run_hooks._test_types import (
    RunHookTestCase,
    RunHookUdfTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.run_hooks.helpers import check_run_hooks
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RunHookTestCase(
            description="one invalid order",
            expected_rows=[(1, False), (1, False), (2, False), (2, True), (3, False), (3, True)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_project_hooks_when_building_then_hooks_follow_the_run(
    test_case: RunHookTestCase, tmp_path: Path
) -> None:
    database: Path = tmp_path / "orders.duckdb"
    assert (
        check_run_hooks(
            tmp_path=tmp_path,
            config=f'''name = "orders"
adapter = "duckdb"
default_target = "dev"
[connection]
database = "{database}"
[targets.dev]
schema = "main"
''',
            schema="main",
            query=lambda sql: query_duckdb(db_path=database, sql=sql),
        )
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        RunHookUdfTestCase(
            description="pre_run before and after the build creates the UDF",
            phase="pre_run",
            expected_rows=[(True,)],
        ),
        RunHookUdfTestCase(
            description="post_run before and after the build creates the UDF",
            phase="post_run",
            expected_rows=[(True,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_hook_calling_a_python_udf_when_building_on_duckdb_then_the_hook_calls_it(
    test_case: RunHookUdfTestCase, tmp_path: Path
) -> None:
    database: Path = tmp_path / "orders.duckdb"
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_hook_udf",
        repo_files={
            "sqlbuild_project.toml": f'''name = "orders"
adapter = "duckdb"
default_target = "dev"
[connection]
database = "{database}"
[targets.dev]
schema = "main"
[hooks]
{test_case.phase} = ['sql("flag_completed")']
''',
            "sql/functions/python/is_completed.py": (
                "from sqlbuild.functions import udf\n\n\n"
                '@udf(arguments={"order_status": "STRING"}, returns="BOOLEAN", runtime_version="3.11")\n'
                "def main(order_status: str | None) -> bool:\n"
                '    """Whether an order status counts as completed."""\n'
                '    return order_status == "completed"\n'
            ),
            "sql/hooks/sql/flag_completed.sql": (
                'HOOK (description "Record whether the UDF sees a completed order.");\n'
                "CREATE OR REPLACE TABLE hook_completed AS "
                "SELECT __udf(\"is_completed\")('completed') AS completed\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders", materialized table);\n'
                "SELECT 'completed' AS status, __udf(\"is_completed\")('completed') AS completed\n"
            ),
        },
    )
    first: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
    assert first.returncode == 0, first.stdout + first.stderr
    assert (
        query_duckdb(db_path=database, sql="SELECT completed FROM hook_completed")
        == test_case.expected_rows
    )
    second: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
    assert second.returncode == 0, second.stdout + second.stderr
    assert (
        query_duckdb(db_path=database, sql="SELECT completed FROM hook_completed")
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        RunHookUdfTestCase(
            description="pre_run runs and the build goes on",
            phase="pre_run",
            expected_rows=[(False,)],
        ),
        RunHookUdfTestCase(
            description="post_run records the failed run",
            phase="post_run",
            expected_rows=[(True,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_python_udf_that_cannot_load_when_building_then_run_hooks_that_skip_it_still_run(
    test_case: RunHookUdfTestCase, tmp_path: Path
) -> None:
    database: Path = tmp_path / "orders.duckdb"
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_hook_broken_udf",
        repo_files={
            "sqlbuild_project.toml": f'''name = "orders"
adapter = "duckdb"
default_target = "dev"
[connection]
database = "{database}"
[targets.dev]
schema = "main"
[hooks]
{test_case.phase} = ['inline_sql("CREATE OR REPLACE TABLE alert_log AS SELECT __run_failed() AS failed")']
''',
            "sql/functions/python/is_completed.py": (
                "import missing_package_for_orders  # noqa: F401\n\n"
                "from sqlbuild.functions import udf\n\n\n"
                '@udf(arguments={"order_status": "STRING"}, returns="BOOLEAN", runtime_version="3.11")\n'
                "def main(order_status: str | None) -> bool:\n"
                '    """Whether an order status counts as completed."""\n'
                '    return order_status == "completed"\n'
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders", materialized table);\nSELECT 1 AS id\n'
            ),
            "sql/models/flagged_orders.sql": (
                'MODEL (description "Flagged orders", materialized table);\n'
                "SELECT __udf(\"is_completed\")('completed') AS completed\n"
            ),
        },
    )
    built: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
    output: str = built.stdout + built.stderr
    assert built.returncode != 0, output
    assert query_duckdb(db_path=database, sql="SELECT count(*) FROM orders") == [(1,)], output
    assert (
        query_duckdb(db_path=database, sql="SELECT failed FROM alert_log")
        == test_case.expected_rows
    ), output
