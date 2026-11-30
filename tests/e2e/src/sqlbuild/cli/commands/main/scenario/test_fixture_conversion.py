"""E2E coverage of scenarios whose fixture CTEs SQLQuack converts, or refuses, for a local run."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.scenario._test_types import (
    FixtureConversionTestCase,
    LeftoverSnapshotsTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.scenario.helpers import (
    build_duckdb_fixture_conversion_project_files,
    build_snowflake_fixture_conversion_project_files,
    run_scenario_test_command,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    run_sqb,
)

_WAREHOUSE_STATEMENTS: str = "on the warehouse ("


@pytest.mark.parametrize(
    "test_case",
    [
        FixtureConversionTestCase(
            description="literal fixtures pass under local without a warehouse connection",
            scenario_name="order_statuses__literal",
            run_on="local",
            expected_exit_code=0,
            expected_fragments=("PASS=1  FAIL=0  TOTAL=1",),
            connects_to_warehouse=False,
            absent_fragments=(_WAREHOUSE_STATEMENTS,),
        ),
        FixtureConversionTestCase(
            description="literal fixtures run locally under auto",
            scenario_name="order_statuses__literal",
            run_on="auto",
            expected_exit_code=0,
            expected_fragments=("PASS=1  FAIL=0  TOTAL=1",),
            connects_to_warehouse=False,
            absent_fragments=(_WAREHOUSE_STATEMENTS,),
        ),
        FixtureConversionTestCase(
            description="a fixture reading a warehouse table is refused under local",
            scenario_name="order_statuses__warehouse_fixture",
            run_on="local",
            expected_exit_code=2,
            expected_fragments=(
                "rewrite fixture `__source__raw_orders` with plain values",
                "0 passed \u00b7 1 couldn't run locally \u00b7 0 failed",
            ),
            connects_to_warehouse=False,
            absent_fragments=(_WAREHOUSE_STATEMENTS,),
        ),
        FixtureConversionTestCase(
            description="a fixture reading a warehouse table runs on the warehouse under auto",
            scenario_name="order_statuses__warehouse_fixture",
            run_on="auto",
            expected_exit_code=1,
            expected_fragments=(),
            connects_to_warehouse=True,
        ),
        FixtureConversionTestCase(
            description="a fixture a SQLQuack guard stops in DuckDB is refused as that guard",
            scenario_name="order_statuses__guarded_fixture",
            run_on="local",
            expected_exit_code=2,
            expected_fragments=(
                "SQLQuack guard",
                "json_fidelity",
                "0 passed \u00b7 1 couldn't run locally \u00b7 0 failed",
            ),
            connects_to_warehouse=False,
            absent_fragments=(
                _WAREHOUSE_STATEMENTS,
                "\u2500\u2500 fixture ",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_scenario_fixtures_when_testing_then_local_runs_need_only_convertible_fixtures(
    test_case: FixtureConversionTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="fixture_conversion",
        repo_files=build_snowflake_fixture_conversion_project_files(),
    )

    result: subprocess.CompletedProcess[str] = run_scenario_test_command(
        project_dir=project_dir, run_on=test_case.run_on, scenario_name=test_case.scenario_name
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert not any(fragment in output for fragment in test_case.absent_fragments), output
    assert (f"Connecting to {test_case.adapter}" in output) is test_case.connects_to_warehouse
    assert not (project_dir / "tests" / "_scenario_snapshots").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        FixtureConversionTestCase(
            description="duckdb literal fixtures run locally and report no warehouse statements",
            scenario_name="order_totals__literal",
            run_on="local",
            expected_exit_code=0,
            expected_fragments=("PASS=1  FAIL=0  TOTAL=1",),
            connects_to_warehouse=False,
            absent_fragments=(_WAREHOUSE_STATEMENTS,),
            adapter="duckdb",
        ),
        FixtureConversionTestCase(
            description="a duckdb fixture reading a warehouse table is refused under local",
            scenario_name="order_totals__warehouse_fixture",
            run_on="local",
            expected_exit_code=2,
            expected_fragments=(
                "fix fixture `__source__raw_orders` or rewrite it with plain values",
                "0 passed \u00b7 1 couldn't run locally \u00b7 0 failed",
            ),
            connects_to_warehouse=False,
            absent_fragments=(_WAREHOUSE_STATEMENTS,),
            adapter="duckdb",
        ),
        FixtureConversionTestCase(
            description="a duckdb fixture reading a warehouse table passes on the warehouse under auto",
            scenario_name="order_totals__warehouse_fixture",
            run_on="auto",
            expected_exit_code=0,
            expected_fragments=("1 scenario runs on the warehouse: fixture 1", "PASS=1  FAIL=0"),
            connects_to_warehouse=True,
            adapter="duckdb",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_duckdb_scenario_fixtures_when_testing_then_local_runs_need_only_convertible_fixtures(
    test_case: FixtureConversionTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="fixture_conversion",
        repo_files=build_duckdb_fixture_conversion_project_files(),
    )
    execute_duckdb(
        db_path=project_dir / "fixture_conversion.duckdb",
        sql="CREATE TABLE archived_orders AS SELECT 1 AS order_id, 15 AS amount",
    )

    result: subprocess.CompletedProcess[str] = run_scenario_test_command(
        project_dir=project_dir, run_on=test_case.run_on, scenario_name=test_case.scenario_name
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert not any(fragment in output for fragment in test_case.absent_fragments), output
    assert (f"Connecting to {test_case.adapter}" in output) is test_case.connects_to_warehouse
    assert not (project_dir / "tests" / "_scenario_snapshots").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        LeftoverSnapshotsTestCase(
            description="compile names a leftover snapshot folder and how to fix it",
            command=("--no-color", "compile"),
            expected_fragments=(
                "tests/_scenario_snapshots/ holds scenario snapshots, which nothing reads",
                "delete tests/_scenario_snapshots/",
            ),
        ),
        LeftoverSnapshotsTestCase(
            description="a local scenario run names it before running anything",
            command=("--no-color", "scenario", "test", "--run-on", "local"),
            expected_fragments=("delete tests/_scenario_snapshots/",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_leftover_scenario_snapshots_when_compiling_then_the_folder_is_named(
    test_case: LeftoverSnapshotsTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="fixture_conversion",
        repo_files={
            **build_snowflake_fixture_conversion_project_files(),
            "tests/_scenario_snapshots/order_statuses__literal/scenario.json": "{}\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode != 0, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert "PASS" not in output, output


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
