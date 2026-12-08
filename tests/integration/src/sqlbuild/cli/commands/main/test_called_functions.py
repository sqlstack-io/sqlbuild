"""A build creates the functions its selected nodes call, and leaves out the functions it excludes."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import CalledFunctionsTestCase
from tests.integration.src.sqlbuild.cli.commands.main.helpers import write_project_files


def _function(name: str, body: str) -> str:
    return (
        f'FUNCTION (\n  description "{name}",\n  arguments (amount INTEGER),\n'
        f"  returns INTEGER,\n);\n\n{body}\n"
    )


_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        '[connection]\ndatabase = "demo.duckdb"\n\n[targets.dev]\n'
    ),
    "sql/functions/sql/udf__rate.sql": _function("Rate", "amount * 2"),
    "sql/functions/sql/udf__tax.sql": _function("Tax", "amount + 1"),
    "sql/models/staging.sql": (
        "MODEL (description 'Staged.', materialized table);\n"
        'SELECT __udf("udf__rate")(3) AS amount\n'
    ),
    "sql/models/mart.sql": (
        "MODEL (description 'Mart.', materialized table);\n"
        'SELECT __udf("udf__tax")(amount) AS amount FROM __ref("staging")\n'
    ),
    "sql/models/report.sql": (
        "MODEL (description 'Report.', materialized table);\nSELECT amount FROM __ref(\"mart\")\n"
    ),
}
_EVERYTHING: tuple[str, ...] = ("build",)


@pytest.mark.parametrize(
    "test_case",
    [
        CalledFunctionsTestCase(
            description="a model whose upstream models call functions builds none of them",
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "report"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("udf__rate", "udf__tax"),
        ),
        CalledFunctionsTestCase(
            description="a model builds the function it calls",
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "mart"),
            expected_exit_code=0,
            expected_present=("udf__tax", "Completed successfully"),
            expected_absent=("udf__rate",),
        ),
        CalledFunctionsTestCase(
            description="an excluded function the warehouse has is used as it is",
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "mart", "--exclude", "kind:udf"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("udf__tax",),
        ),
        CalledFunctionsTestCase(
            description="an excluded function the warehouse lacks fails the model naming it",
            earlier_builds=(("build", "--select", "staging"),),
            command_args=("build", "--select", "mart", "--exclude", "kind:udf"),
            expected_exit_code=1,
            expected_present=(
                "N010",
                "function udf__tax doesn't exist in demo.main; this build excludes it, "
                "so build it first",
            ),
            expected_absent=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_called_functions_when_building_then_only_selected_nodes_functions_are_created(
    test_case: CalledFunctionsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_project_files(project_dir=tmp_path, files=_PROJECT_FILES)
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
