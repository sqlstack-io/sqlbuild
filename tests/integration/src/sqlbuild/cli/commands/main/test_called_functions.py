"""A build creates the functions its selected nodes call, and leaves out the functions it excludes."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import run_cli as main
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    CalledFunctionsTestCase,
    ConnectionFunctionsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    refuse_registration,
    sql_function_file,
    write_project_files,
)

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        '[connection]\ndatabase = "demo.duckdb"\n\n[targets.dev]\n'
    ),
    "sql/functions/sql/udf__rate.sql": sql_function_file(name="Rate", body="amount * 2"),
    "sql/functions/sql/udf__tax.sql": sql_function_file(name="Tax", body="amount + 1"),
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
    "orchestration/jobs/mart_job.toml": (
        'name = "mart_job"\ndescription = "The mart, with the functions another job creates."\n'
        'select = "mart"\nexclude = "kind:udf"\n'
    ),
}
_EVERYTHING: tuple[str, ...] = ("build",)

_PYTHON_FUNCTION_FILES: dict[str, str] = {
    "sqlbuild_project.toml": _PROJECT_FILES["sqlbuild_project.toml"],
    "sql/functions/python/is_paid.py": (
        "from sqlbuild.functions import udf\n\n\n"
        '@udf(arguments={"status": "STRING"}, returns="BOOLEAN", runtime_version="3.11")\n'
        "def main(status: str | None) -> bool:\n"
        '    """Whether an order is paid."""\n'
        '    return status == "paid"\n'
    ),
    "sql/models/paid_view.sql": (
        "MODEL (description 'Paid flags.', materialized view);\n"
        "SELECT __udf(\"is_paid\")('paid') AS paid\n"
    ),
    "sql/models/paid_report.sql": (
        "MODEL (description 'Paid report.', materialized table);\n"
        'SELECT paid FROM __ref("paid_view")\n'
    ),
    "sql/models/paid_direct.sql": (
        "MODEL (description 'Paid directly.', materialized table);\n"
        "SELECT __udf(\"is_paid\")('paid') AS paid\n"
    ),
}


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
            description="a job that excludes the function its model calls leaves it to the warehouse",
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "job:mart_job"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("udf__tax", "udf__rate"),
        ),
        CalledFunctionsTestCase(
            description="a model selected beside such a job still builds the function it calls",
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "job:mart_job", "staging"),
            expected_exit_code=0,
            expected_present=("udf__rate", "Completed successfully"),
            expected_absent=("udf__tax",),
        ),
        CalledFunctionsTestCase(
            description="an excluded function the warehouse lacks fails the model naming it",
            earlier_builds=(("build", "--select", "staging"),),
            command_args=("build", "--select", "mart", "--exclude", "kind:udf"),
            expected_exit_code=1,
            expected_present=(
                "N010",
                "function udf__tax doesn't exist in main; this build excludes it, "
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


@pytest.mark.parametrize(
    "test_case",
    [
        ConnectionFunctionsTestCase(
            description="a Python function an unselected view calls is registered for the build",
            persists_python_functions=False,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "paid_report"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("N010", "does not exist"),
        ),
        ConnectionFunctionsTestCase(
            description="an excluded Python function a selected model calls is still registered",
            persists_python_functions=False,
            earlier_builds=(),
            command_args=("build", "--select", "paid_direct", "--exclude", "kind:udf"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("N010", "does not exist"),
        ),
        ConnectionFunctionsTestCase(
            description="a build that creates no functions still registers the Python ones",
            persists_python_functions=False,
            earlier_builds=(),
            command_args=("build", "--no-functions", "--select", "paid_direct"),
            expected_exit_code=0,
            expected_present=("Completed successfully",),
            expected_absent=("N010", "does not exist"),
        ),
        ConnectionFunctionsTestCase(
            description="the plan lists a registered Python function, not as a warning",
            persists_python_functions=False,
            earlier_builds=(),
            command_args=("plan", "--select", "paid_direct", "--exclude", "kind:udf"),
            expected_exit_code=0,
            expected_present=("Registered for this connection", "is_paid"),
            expected_absent=("Changed functions", "warning"),
        ),
        ConnectionFunctionsTestCase(
            description="an adapter that persists Python functions neither creates nor registers it",
            persists_python_functions=True,
            earlier_builds=(),
            command_args=("plan", "--select", "paid_direct", "--exclude", "kind:udf"),
            expected_exit_code=0,
            expected_present=("paid_direct",),
            expected_absent=("is_paid", "Registered for this connection"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_connection_scoped_python_function_when_building_then_it_is_registered_not_created(
    test_case: ConnectionFunctionsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    write_project_files(project_dir=tmp_path, files=_PYTHON_FUNCTION_FILES)
    for earlier in test_case.earlier_builds:
        earlier_exit: int = main(["--project-dir", str(tmp_path), "--no-color", *earlier])
        assert earlier_exit == 0, "".join(capsys.readouterr())
    _ = capsys.readouterr()
    monkeypatch.setattr(
        DuckDbAdapter,
        "persists_python_functions",
        lambda self: test_case.persists_python_functions,
    )

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.command_args])
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    assert {fragment: fragment in captured for fragment in test_case.expected_present} == (
        dict.fromkeys(test_case.expected_present, True)
    ), captured
    assert {fragment: fragment in captured for fragment in test_case.expected_absent} == (
        dict.fromkeys(test_case.expected_absent, False)
    ), captured


@pytest.mark.parametrize(
    "test_case",
    [
        ConnectionFunctionsTestCase(
            description="a Python function an unselected view calls fails the build naming it",
            persists_python_functions=False,
            earlier_builds=(_EVERYTHING,),
            command_args=("build", "--select", "paid_report"),
            expected_exit_code=1,
            expected_present=("is_paid", "[F004] registration refused", "Completed with errors"),
            expected_absent=("Completed successfully",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_python_function_that_fails_to_register_when_building_then_the_build_names_it(
    test_case: ConnectionFunctionsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    write_project_files(project_dir=tmp_path, files=_PYTHON_FUNCTION_FILES)
    for earlier in test_case.earlier_builds:
        earlier_exit: int = main(["--project-dir", str(tmp_path), "--no-color", *earlier])
        assert earlier_exit == 0, "".join(capsys.readouterr())
    _ = capsys.readouterr()
    monkeypatch.setattr(DuckDbAdapter, "register_python_function", refuse_registration)

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", *test_case.command_args])
    captured: str = "".join(capsys.readouterr())

    assert exit_code == test_case.expected_exit_code, captured
    assert {fragment: fragment in captured for fragment in test_case.expected_present} == (
        dict.fromkeys(test_case.expected_present, True)
    ), captured
    assert {fragment: fragment in captured for fragment in test_case.expected_absent} == (
        dict.fromkeys(test_case.expected_absent, False)
    ), captured
