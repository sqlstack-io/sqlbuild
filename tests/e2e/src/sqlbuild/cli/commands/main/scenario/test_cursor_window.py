"""E2E coverage of a microbatch model's first-build window taken from its scenario fixture."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.scenario._test_types import (
    CursorWindowScenarioTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.scenario.helpers import (
    OfflineRun,
    build_cursor_window_project_files,
    build_cursor_window_snowflake_toml,
    run_sqb_offline,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project

_SNOWFLAKE: str = build_cursor_window_snowflake_toml()
_DUCKDB: str = (
    'name = "cursor_window"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "cursor_window.duckdb"\n'
)
_SUPPORTED: tuple[str, ...] = (
    "orders__empty",
    "orders__batch_boundaries",
    "orders__from_cursor_start",
    "order_totals__declared_type",
)


@pytest.mark.parametrize(
    "test_case",
    [
        CursorWindowScenarioTestCase(
            description="snowflake run locally binds the window from the fixtures",
            project_toml=_SNOWFLAKE,
            timestamp_type="TIMESTAMP_NTZ",
            run_on="local",
            scenarios=_SUPPORTED,
            expected_exit_code=0,
            expected_text="PASS=4  FAIL=0  TOTAL=4",
            expected_network_attempts=False,
        ),
        CursorWindowScenarioTestCase(
            description="snowflake run on auto stays local",
            project_toml=_SNOWFLAKE,
            timestamp_type="TIMESTAMP_NTZ",
            run_on="auto",
            scenarios=_SUPPORTED,
            expected_exit_code=0,
            expected_text="PASS=4  FAIL=0  TOTAL=4",
            expected_network_attempts=False,
        ),
        CursorWindowScenarioTestCase(
            description="duckdb warehouse binds the same window",
            project_toml=_DUCKDB,
            timestamp_type="TIMESTAMP",
            run_on="warehouse",
            scenarios=_SUPPORTED,
            expected_exit_code=0,
            expected_text="PASS=4  FAIL=0  TOTAL=4",
            expected_network_attempts=False,
        ),
        CursorWindowScenarioTestCase(
            description="duckdb warehouse keeps a merge model's planned window",
            project_toml=_DUCKDB,
            timestamp_type="TIMESTAMP",
            run_on="warehouse",
            scenarios=("order_status__far_apart_loads", "order_status__empty"),
            expected_exit_code=0,
            expected_text="PASS=2  FAIL=0  TOTAL=2",
            expected_network_attempts=False,
        ),
        CursorWindowScenarioTestCase(
            description="a window DuckDB cannot hold is refused locally without connecting",
            project_toml=_SNOWFLAKE,
            timestamp_type="TIMESTAMP_NTZ",
            run_on="local",
            scenarios=("orders__after_duckdb_range",),
            expected_exit_code=2,
            expected_text="0 passed · 1 couldn't run locally · 0 failed",
            expected_network_attempts=False,
        ),
        CursorWindowScenarioTestCase(
            description="a window DuckDB cannot hold goes to the warehouse on auto",
            project_toml=_SNOWFLAKE,
            timestamp_type="TIMESTAMP_NTZ",
            run_on="auto",
            scenarios=("orders__after_duckdb_range",),
            expected_exit_code=1,
            expected_text="could not connect to the snowflake warehouse",
            expected_network_attempts=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_microbatch_model_without_a_build_when_testing_its_scenarios_then_fixtures_give_window(
    test_case: CursorWindowScenarioTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_window",
        repo_files=build_cursor_window_project_files(
            project_toml=test_case.project_toml, timestamp_type=test_case.timestamp_type
        ),
    )

    run: OfflineRun = run_sqb_offline(
        command=(
            "--no-color",
            "scenario",
            "test",
            "--run-on",
            test_case.run_on,
            *test_case.scenarios,
        ),
        project_dir=project_dir,
        tmp_path=tmp_path,
    )

    output: str = run.result.stdout + run.result.stderr
    assert run.result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output
    assert bool(run.network_attempts) == test_case.expected_network_attempts, run.network_attempts


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
