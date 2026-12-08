"""Whether a build runs SQL unit tests: the command line, then a job, a target, the project, else on."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import RunTestsLevelTestCase
from tests.integration.src.sqlbuild.cli.commands.main.helpers import write_project_files

_TEST_RAN: str = "Checks  PASS=1"


def _project_files(test_case: RunTestsLevelTestCase) -> dict[str, str]:
    targets: str = "".join(
        f"[targets.{name}]\n{test_case.target_settings.get(name, '')}\n" for name in ("dev", "prod")
    )
    files: dict[str, str] = {
        "sqlbuild_project.toml": (
            'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
            f'[connection]\ndatabase = "demo.duckdb"\n\n{targets}\n[settings]\n{test_case.settings}\n'
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Orders.', materialized table);\nSELECT 4 AS order_id\n"
        ),
        "tests/unit/test_orders.sql": (
            "TEST();\n\nWITH\n__expected__orders AS (SELECT 4 AS order_id)\nSELECT 1\n"
        ),
        "orchestration/jobs/checked_job.toml": (
            'name = "checked_job"\ndescription = "Orders, tested."\nselect = "orders"\n\n'
            "[settings]\nrun_tests = true\n"
        ),
    }
    if test_case.local_settings is not None:
        files["sqlbuild_local.toml"] = f"[settings]\n{test_case.local_settings}\n"
    return files


@pytest.mark.parametrize(
    "test_case",
    [
        RunTestsLevelTestCase(
            description="a target turning tests off skips them in its builds",
            target_settings={"prod": "run_tests = false"},
            settings="",
            command_args=("build", "--verbose", "--target", "prod", "--select", "orders"),
            expected_present=("run_tests    off (target prod)", "Completed successfully"),
            expected_absent=(_TEST_RAN,),
        ),
        RunTestsLevelTestCase(
            description="another target keeps running tests by default",
            target_settings={"prod": "run_tests = false"},
            settings="",
            command_args=("build", "--verbose", "--select", "orders"),
            expected_present=("run_tests    on (default)", _TEST_RAN),
            expected_absent=("SQL unit tests:",),
        ),
        RunTestsLevelTestCase(
            description="the plan names the target that turned tests off",
            target_settings={"prod": "run_tests = false"},
            settings="",
            command_args=("plan", "--target", "prod", "--select", "orders"),
            expected_present=("SQL unit tests: off (target prod)",),
            expected_absent=(),
        ),
        RunTestsLevelTestCase(
            description="a job's run_tests beats the target's",
            target_settings={"prod": "run_tests = false"},
            settings="",
            command_args=("build", "--verbose", "--target", "prod", "--select", "job:checked_job"),
            expected_present=("run_tests    on (job checked_job)", _TEST_RAN),
            expected_absent=("target prod",),
        ),
        RunTestsLevelTestCase(
            description="--no-tests beats a target that turns tests on",
            target_settings={"dev": "run_tests = true"},
            settings="",
            command_args=("build", "--verbose", "--no-tests", "--select", "orders"),
            expected_present=("run_tests    off (--no-tests)",),
            expected_absent=(_TEST_RAN,),
        ),
        RunTestsLevelTestCase(
            description="a target's true beats the project's false",
            target_settings={"dev": "run_tests = true"},
            settings="run_tests = false",
            command_args=("build", "--verbose", "--select", "orders"),
            expected_present=("run_tests    on (target dev)", _TEST_RAN),
            expected_absent=(),
        ),
        RunTestsLevelTestCase(
            description="a target without run_tests inherits the project's false",
            target_settings={"dev": "run_tests = true"},
            settings="run_tests = false",
            command_args=("build", "--verbose", "--target", "prod", "--select", "orders"),
            expected_present=("run_tests    off (project settings)",),
            expected_absent=(_TEST_RAN,),
        ),
        RunTestsLevelTestCase(
            description="sqlbuild_local.toml's [settings] beats the project file's",
            target_settings={},
            settings="run_tests = true",
            local_settings="run_tests = false",
            command_args=("build", "--verbose", "--select", "orders"),
            expected_present=("run_tests    off (project settings)",),
            expected_absent=(_TEST_RAN,),
        ),
        RunTestsLevelTestCase(
            description="sqb test runs the tests a target turns off in builds",
            target_settings={"prod": "run_tests = false"},
            settings="run_tests = false",
            command_args=("test", "--target", "prod"),
            expected_present=("test_orders",),
            expected_absent=("FAIL=1",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_run_tests_at_some_level_when_running_then_the_first_level_that_sets_it_decides(
    test_case: RunTestsLevelTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_project_files(project_dir=tmp_path, files=_project_files(test_case))

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.command_args])
    captured: str = "".join(capsys.readouterr())

    assert exit_code == 0, captured
    assert {fragment: fragment in captured for fragment in test_case.expected_present} == (
        dict.fromkeys(test_case.expected_present, True)
    ), captured
    assert {fragment: fragment in captured for fragment in test_case.expected_absent} == (
        dict.fromkeys(test_case.expected_absent, False)
    ), captured
