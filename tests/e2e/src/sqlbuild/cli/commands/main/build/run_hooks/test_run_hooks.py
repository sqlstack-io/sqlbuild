"""Run hooks on DuckDB."""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.run_hooks._test_types import RunHookTestCase
from tests.e2e.src.sqlbuild.cli.commands.main.build.run_hooks.helpers import check_run_hooks
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import query_duckdb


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
