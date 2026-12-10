"""Whether a build creates functions: the command line, then a job, a target, the project, else on."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    BuildFunctionsLevelTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    build_functions_project_files,
    write_project_files,
)

_FUNCTIONS_JOB: str = (
    'name = "functions_job"\ndescription = "Every function."\nselect = "kind:udf"\n\n'
    "[settings]\nbuild_functions = true\n"
)
_MART_JOB: str = 'name = "mart_job"\ndescription = "The mart."\nselect = "mart"\n'
_QUIET_MART_JOB: str = (
    'name = "quiet_mart_job"\ndescription = "The mart, without functions."\nselect = "mart"\n\n'
    "[settings]\nbuild_functions = false\n"
)
_JOBS: dict[str, str] = {
    "functions_job": _FUNCTIONS_JOB,
    "mart_job": _MART_JOB,
    "quiet_mart_job": _QUIET_MART_JOB,
}
_EVERYTHING: tuple[str, ...] = ("build",)


@pytest.mark.parametrize(
    "test_case",
    [
        BuildFunctionsLevelTestCase(
            description="a target turning functions off creates none in its builds",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--verbose", "--target", "prod", "--select", "mart"),
            expected_exit_code=0,
            expected_present=("functions    off (target prod)", "Completed successfully"),
            expected_absent=("udf__tax START",),
        ),
        BuildFunctionsLevelTestCase(
            description="another target keeps creating them by default",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--verbose", "--select", "mart"),
            expected_exit_code=0,
            expected_present=(
                "functions    on (default)",
                "udf__tax START",
                "Completed successfully",
            ),
            expected_absent=("Functions:",),
        ),
        BuildFunctionsLevelTestCase(
            description="the plan names the target that turned functions off",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("plan", "--target", "prod", "--select", "mart"),
            expected_exit_code=0,
            expected_present=("Functions: off (target prod)",),
            expected_absent=(),
        ),
        BuildFunctionsLevelTestCase(
            description="a job's build_functions beats the target's",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(),
            command_args=(
                "build",
                "--verbose",
                "--target",
                "prod",
                "--select",
                "job:functions_job",
            ),
            expected_exit_code=0,
            expected_present=(
                "functions    on (job functions_job)",
                "udf__rate START",
                "udf__tax START",
            ),
            expected_absent=("target prod)",),
        ),
        BuildFunctionsLevelTestCase(
            description="a job turning functions off leaves out those its models call",
            target_settings={},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--verbose", "--select", "job:quiet_mart_job"),
            expected_exit_code=0,
            expected_present=("functions    off (job quiet_mart_job)", "Completed successfully"),
            expected_absent=("udf__tax START",),
        ),
        BuildFunctionsLevelTestCase(
            description="a job leaving functions unset beats one turning them off in one build",
            target_settings={},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=(
                "build",
                "--verbose",
                "--select",
                "job:mart_job job:quiet_mart_job",
            ),
            expected_exit_code=0,
            expected_present=("udf__tax START", "Completed successfully"),
            expected_absent=("job quiet_mart_job)",),
        ),
        BuildFunctionsLevelTestCase(
            description="a job turning functions on creates those its models call",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs={
                **_JOBS,
                "mart_job": _MART_JOB + "\n[settings]\nbuild_functions = true\n",
            },
            earlier_builds=(("build", "--select", "staging"),),
            command_args=("build", "--verbose", "--target", "prod", "--select", "job:mart_job"),
            expected_exit_code=0,
            expected_present=(
                "functions    off (target prod), on (job mart_job)",
                "udf__tax START",
                "Completed successfully",
            ),
            expected_absent=("udf__rate START",),
        ),
        BuildFunctionsLevelTestCase(
            description="a job the target leaves functions out of is not refused",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--target", "prod", "--select", "job:mart_job"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("--select names functions", "udf__tax"),
        ),
        BuildFunctionsLevelTestCase(
            description="a function selected beside a job is refused when the target leaves it out",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(),
            command_args=("build", "--target", "prod", "--select", "job:mart_job udf__rate"),
            expected_exit_code=1,
            expected_present=(
                "--select names functions udf__rate but build_functions is false (target prod)",
            ),
            expected_absent=("Completed successfully",),
        ),
        BuildFunctionsLevelTestCase(
            description="--no-functions beats a target that turns them on",
            target_settings={"dev": "build_functions = true"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--verbose", "--no-functions", "--select", "mart"),
            expected_exit_code=0,
            expected_present=("functions    off (--no-functions)", "Completed successfully"),
            expected_absent=("udf__tax START",),
        ),
        BuildFunctionsLevelTestCase(
            description="--no-functions with functions selected builds nothing and is not refused",
            target_settings={},
            settings="",
            jobs=_JOBS,
            earlier_builds=(),
            command_args=("build", "--verbose", "--no-functions", "--select", "udf__tax"),
            expected_exit_code=0,
            expected_present=("functions    off (--no-functions)",),
            expected_absent=("--select names functions",),
        ),
        BuildFunctionsLevelTestCase(
            description="a target without build_functions inherits the project's false",
            target_settings={"dev": "build_functions = true"},
            settings="build_functions = false",
            jobs=_JOBS,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--verbose", "--target", "prod", "--select", "mart"),
            expected_exit_code=0,
            expected_present=("functions    off (project settings)", "Completed successfully"),
            expected_absent=("udf__tax START",),
        ),
        BuildFunctionsLevelTestCase(
            description="a model calling a function no build created names the setting",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(("build", "--select", "staging"),),
            command_args=("build", "--target", "prod", "--select", "mart"),
            expected_exit_code=1,
            expected_present=(
                "N010",
                "function udf__tax doesn't exist in main; build_functions = false, "
                "so run the job that builds functions",
            ),
            expected_absent=("this build excludes it",),
        ),
        BuildFunctionsLevelTestCase(
            description="an ad-hoc build selecting a function the target leaves out is refused",
            target_settings={"prod": "build_functions = false"},
            settings="",
            jobs=_JOBS,
            earlier_builds=(),
            command_args=("build", "--target", "prod", "--select", "udf__tax"),
            expected_exit_code=1,
            expected_present=(
                "--select names functions udf__tax but build_functions is false (target prod)",
            ),
            expected_absent=("Completed successfully",),
        ),
        BuildFunctionsLevelTestCase(
            description="a job selecting functions it would not build fails the compile",
            target_settings={},
            settings="build_functions = false",
            jobs={
                **_JOBS,
                "tax_job": 'name = "tax_job"\ndescription = "Tax."\nselect = "udf__tax"\n',
            },
            earlier_builds=(),
            command_args=("compile",),
            expected_exit_code=1,
            expected_present=(
                "D017",
                "job tax_job: selects functions udf__tax but build_functions is false "
                "(project settings)",
            ),
            expected_absent=("functions_job", "mart_job"),
        ),
        BuildFunctionsLevelTestCase(
            description="a job turning functions off for itself while selecting them fails",
            target_settings={},
            settings="",
            jobs={
                **_JOBS,
                "tax_job": (
                    'name = "tax_job"\ndescription = "Tax."\nselect = "udf__tax+"\n\n'
                    "[settings]\nbuild_functions = false\n"
                ),
            },
            earlier_builds=(),
            command_args=("compile",),
            expected_exit_code=1,
            expected_present=(
                "tax_job.toml:6:",
                "job tax_job: selects functions udf__tax but build_functions is false "
                "(the job's [settings])",
            ),
            expected_absent=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_build_functions_at_some_level_when_running_then_the_first_level_that_sets_it_decides(
    test_case: BuildFunctionsLevelTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_project_files(
        project_dir=tmp_path,
        files=build_functions_project_files(
            target_settings=test_case.target_settings,
            settings=test_case.settings,
            jobs=test_case.jobs,
        ),
    )
    for earlier in test_case.earlier_builds:
        earlier_exit: int = main(["--project-dir", str(tmp_path), "--no-color", *earlier])
        assert earlier_exit == 0, "".join(capsys.readouterr())
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.command_args])
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    assert {fragment: fragment in captured for fragment in test_case.expected_present} == (
        dict.fromkeys(test_case.expected_present, True)
    ), captured
    assert {fragment: fragment in captured for fragment in test_case.expected_absent} == (
        dict.fromkeys(test_case.expected_absent, False)
    ), captured
