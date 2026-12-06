"""E2E coverage of local scenarios that read a seed from its project file instead of a fixture."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.scenario._test_types import (
    LocalSeedScenarioTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.scenario.helpers import (
    build_snowflake_seed_scenario_project_files,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        LocalSeedScenarioTestCase(
            description="an unmocked seed loads its file's rows with the declared types",
            scenario="order_amounts__seed_file",
            expected_exit_code=0,
            expected_texts=("PASS=1  FAIL=0",),
        ),
        LocalSeedScenarioTestCase(
            description="a seed fixture overrides the file",
            scenario="order_amounts__seed_fixture",
            expected_exit_code=0,
            expected_texts=("PASS=1  FAIL=0",),
        ),
        LocalSeedScenarioTestCase(
            description="a seed type SQLBabel can't load refuses, naming the seed and column",
            scenario="order_depots__geography",
            expected_exit_code=2,
            expected_texts=(
                "GEOGRAPHY (depots.LOCATION)",
                "seed 'depots' column LOCATION has type GEOGRAPHY, which SQLBabel can't load "
                "into DuckDB",
                "give the scenario rows for it in a `__seed__depots` fixture",
            ),
        ),
        LocalSeedScenarioTestCase(
            description="a value the declared type can't hold fails the load, naming the file",
            scenario="order_rates__broken_value",
            expected_exit_code=1,
            expected_texts=(
                "X502",
                "scenario seed 'rates' failed to load from sql/seeds/rates.csv",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_scenario_reading_seed_without_fixture_when_running_locally_then_loads_its_file(
    test_case: LocalSeedScenarioTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_seed_scenarios",
        repo_files=build_snowflake_seed_scenario_project_files(),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "scenario",
            "test",
            "--run-on",
            "local",
            "--verbose",
            test_case.scenario,
        ),
        project_dir=project_dir,
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    for expected_text in test_case.expected_texts:
        assert expected_text in output, output


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
