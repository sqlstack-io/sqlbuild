"""A project file declares a variable in `[vars.<name>]`; every other layer only sets its value.

A declaration's `default` is the project's value, and a value outside its `allowed` values fails
the compile whichever layer sets it, naming the value. A default also fixes the type every
layer must set, and an integer satisfies a decimal default. Text an environment variable expands to
is read as the default's type.
"""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    DeclaredVariableCliTestCase,
    EnvironmentVariableCliTestCase,
    RejectedDeclaredVariableCliTestCase,
    RejectedEnvironmentVariableCliTestCase,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_PROJECT_HEAD: str = (
    'name = "shop"\n'
    'adapter = "duckdb"\n'
    'default_target = "dev"\n\n'
    "[connections.local]\n"
    'database = "shop.duckdb"\n\n'
    "[targets.dev]\n"
    'schema = "dev"\n\n'
    "[targets.prod]\n"
    'schema = "prod"\n\n'
    "[targets.prod.vars]\n"
    'lookback_days = "14"\n\n'
    "[vars]\n"
    'region = "eu"\n\n'
)
_ALLOWED: str = (
    "[vars.lookback_days]\n"
    'default = "7"\n'
    'description = "Days of orders to reload."\n'
    'allowed = ["7", "14", "30"]\n'
)
_MODEL_SQL: str = (
    'MODEL (description "Orders.", materialized table);\n\n'
    "SELECT @@lookback_days AS lookback_days, '@@region' AS region\n"
)
_FILES: dict[str, str] = {
    "sql/models/orders.sql": _MODEL_SQL,
    "orchestration/jobs/orders_job.toml": (
        'name = "orders_job"\ndescription = "Orders."\nselect = "orders"\n\n'
        '[settings]\nvars = { lookback_days = "30" }\n'
    ),
    "orchestration/jobs/wide_job.toml": (
        'name = "wide_job"\ndescription = "Wide."\nselect = "orders"\n\n'
        '[settings]\nvars = { lookback_days = "90" }\n'
    ),
}
_FROM_ENVIRONMENT: str = '[vars]\nlookback_days = "${ENV:SQB_TEST_LOOKBACK_DAYS}"\n'
_INTEGER_ALLOWED: str = "[vars.lookback_days]\ndefault = 7\nallowed = [7, 14, 30]\n"
_DISALLOWED: str = "which is not one of its allowed values: '7', '14', '30'"


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredVariableCliTestCase(
            description="a plain decimal default accepts an integer over a local value",
            declaration="lookback_days = 7.5\n",
            local_toml='[vars]\nlookback_days = "seven"\n',
            argv=("build", "--vars", "lookback_days=30"),
            expected_schema="dev",
            expected_order_rows=((30, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="the default is the value",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build",),
            expected_schema="dev",
            expected_order_rows=((7, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a target value replaces the default",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build", "--target", "prod"),
            expected_schema="prod",
            expected_order_rows=((14, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a job value replaces the default",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build", "--select", "job:orders_job"),
            expected_schema="dev",
            expected_order_rows=((30, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a command-line value replaces the local value",
            declaration=_ALLOWED,
            local_toml='[vars]\nlookback_days = "14"\n',
            argv=("build", "--vars", '{"lookback_days": "30"}'),
            expected_schema="dev",
            expected_order_rows=((30, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a declaration without allowed values takes any text",
            declaration='[vars.lookback_days]\ndefault = "7"\n',
            local_toml='[vars]\nlookback_days = "45"\n',
            argv=("build",),
            expected_schema="dev",
            expected_order_rows=((45, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a declaration without allowed values keeps a structured override",
            declaration=_ALLOWED + '\n[vars.options]\ndescription = "Free-form options."\n',
            local_toml="",
            argv=("build", "--vars", '{"options": {"retries": 2, "tags": ["a"]}}'),
            expected_schema="dev",
            expected_order_rows=((7, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="an integer default with integer allowed values takes an integer override",
            declaration="[vars.lookback_days]\ndefault = 7\nallowed = [7, 14, 30]\n",
            local_toml="[vars]\nlookback_days = 14\n",
            argv=("build",),
            expected_schema="dev",
            expected_order_rows=((14, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a decimal default takes an integer override",
            declaration="[vars.lookback_days]\ndefault = 7.5\n",
            local_toml="",
            argv=("build", "--vars", "lookback_days=30"),
            expected_schema="dev",
            expected_order_rows=((30, "eu"),),
        ),
        DeclaredVariableCliTestCase(
            description="a declaration without a default takes the value another layer sets",
            declaration='[vars.lookback_days]\nallowed = ["7", "14", "30"]\n',
            local_toml="",
            argv=("build", "--target", "prod"),
            expected_schema="prod",
            expected_order_rows=((14, "eu"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_declared_variable_when_building_then_each_layer_sets_its_value(
    test_case: DeclaredVariableCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_files(
        project_dir=tmp_path,
        files=_FILES
        | {
            "sqlbuild_project.toml": _PROJECT_HEAD + test_case.declaration,
            "sqlbuild_local.toml": test_case.local_toml,
        },
    )

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), *test_case.argv])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 0, output
    with duckdb.connect(str(tmp_path / "shop.duckdb"), read_only=True) as connection:
        rows: list[tuple[object, ...]] = connection.sql(
            f"SELECT * FROM {test_case.expected_schema}.orders"
        ).fetchall()
    assert tuple(rows) == test_case.expected_order_rows


@pytest.mark.parametrize(
    "test_case",
    [
        RejectedDeclaredVariableCliTestCase(
            description="a plain integer default rejects target text",
            declaration="lookback_days = 7\n",
            local_toml="",
            argv=("build", "--target", "prod"),
            expected_fragments=(
                "error[P001]",
                "must be an integer, as its default is, but is set to '14'",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a plain boolean default rejects a local integer",
            declaration="lookback_days = true\n",
            local_toml="[vars]\nlookback_days = 1\n",
            argv=("build",),
            expected_fragments=(
                "error[P001]",
                "must be a boolean, as its default is, but is set to 1",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a plain text default rejects a command-line integer",
            declaration='lookback_days = "7"\n',
            local_toml="",
            argv=("build", "--vars", "lookback_days=14"),
            expected_fragments=("error[P001]", "must be text, as its default is, but is set to 14"),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a plain list default rejects a scalar",
            declaration="lookback_days = [7]\n",
            local_toml="",
            argv=("build", "--vars", "lookback_days=14"),
            expected_fragments=(
                "error[P001]",
                "must be a list, as its default is, but is set to 14",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a local value outside allowed fails and names the value",
            declaration=_ALLOWED,
            local_toml='[vars]\nlookback_days = "6000017"\n',
            argv=("build",),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to '6000017'",
                _DISALLOWED,
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a local target value outside allowed fails",
            declaration=_ALLOWED,
            local_toml='[targets.prod.vars]\nlookback_days = "21"\n',
            argv=("build", "--target", "prod"),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to '21'",
                _DISALLOWED,
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a job value outside allowed fails",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build", "--select", "job:wide_job"),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to '90'",
                _DISALLOWED,
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a command-line value outside allowed fails",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build", "--vars", '{"lookback_days": "365"}'),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to '365'",
                _DISALLOWED,
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a structured command-line value for a text default fails",
            declaration=_ALLOWED,
            local_toml="",
            argv=("build", "--vars", '{"lookback_days": {"days": 7}}'),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be text, as its default is, but is set to "
                "{'days': 7}",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a default outside allowed fails at config load",
            declaration='[vars.lookback_days]\ndefault = "5"\nallowed = ["7", "14"]\n',
            local_toml="",
            argv=("build",),
            expected_fragments=(
                "error[D001]",
                "[vars.lookback_days] default '5' is not one of its allowed values: '7', '14'",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="an unknown declaration key fails at config load",
            declaration='[vars.lookback_days]\ndefault = "7"\nrequired = true\n',
            local_toml="",
            argv=("build",),
            expected_fragments=(
                "error[D001]",
                "[vars.lookback_days] contains unknown key(s): required",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a text value for an integer default fails, naming the value",
            declaration="[vars.lookback_days]\ndefault = 7\n",
            local_toml='[vars]\nlookback_days = "seven"\n',
            argv=("build",),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be an integer, as its default is, but is set to 'seven'",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a boolean command-line value for an integer default fails",
            declaration="[vars.lookback_days]\ndefault = 7\n",
            local_toml="",
            argv=("build", "--vars", "lookback_days=true"),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be an integer, as its default is, but is set to True",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="a text job value for an integer default fails",
            declaration="[vars.lookback_days]\ndefault = 7\n",
            local_toml="",
            argv=("build", "--select", "job:orders_job"),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be an integer, as its default is, but is set to '30'",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="an integer allowed value doesn't admit the same number as text",
            declaration="[vars.lookback_days]\nallowed = [7, 14]\n",
            local_toml='[vars]\nlookback_days = "7"\n',
            argv=("build",),
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to '7', which is not one of its allowed values: 7, 14",
            ),
        ),
        RejectedDeclaredVariableCliTestCase(
            description="allowed values that are tables fail at config load",
            declaration='[vars.lookback_days]\nallowed = [{ days = "7" }]\n',
            local_toml="",
            argv=("build",),
            expected_fragments=(
                "error[D001]",
                "[vars.lookback_days] allowed must be a list of text, numbers or booleans",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_disallowed_declaration_or_value_when_building_then_it_fails_naming_the_value(
    test_case: RejectedDeclaredVariableCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_files(
        project_dir=tmp_path,
        files=_FILES
        | {
            "sqlbuild_project.toml": _PROJECT_HEAD + test_case.declaration,
            "sqlbuild_local.toml": test_case.local_toml,
        },
    )

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), *test_case.argv])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 1, output
    assert {fragment: fragment in output for fragment in test_case.expected_fragments} == (
        dict.fromkeys(test_case.expected_fragments, True)
    ), output
    assert not (tmp_path / "shop.duckdb").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        EnvironmentVariableCliTestCase(
            description="a plain integer default reads the environment's text as an integer",
            declaration="lookback_days = 7\n",
            environment_value="14",
            expected_order_rows=((14, "eu"),),
        ),
        EnvironmentVariableCliTestCase(
            description="an integer default reads the environment's text as an integer",
            declaration=_INTEGER_ALLOWED,
            environment_value="14",
            expected_order_rows=((14, "eu"),),
        ),
        EnvironmentVariableCliTestCase(
            description="a decimal default reads the environment's whole number as an integer",
            declaration="[vars.lookback_days]\ndefault = 7.5\n",
            environment_value=" 30 ",
            expected_order_rows=((30, "eu"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_environment_value_when_building_then_it_is_read_as_the_default_s_type(
    test_case: EnvironmentVariableCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("SQB_TEST_LOOKBACK_DAYS", test_case.environment_value)
    write_files(
        project_dir=tmp_path,
        files=_FILES
        | {
            "sqlbuild_project.toml": _PROJECT_HEAD + test_case.declaration,
            "sqlbuild_local.toml": _FROM_ENVIRONMENT,
        },
    )

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), "build"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 0, output
    with duckdb.connect(str(tmp_path / "shop.duckdb"), read_only=True) as connection:
        rows: list[tuple[object, ...]] = connection.sql("SELECT * FROM dev.orders").fetchall()
    assert tuple(rows) == test_case.expected_order_rows


@pytest.mark.parametrize(
    "test_case",
    [
        RejectedEnvironmentVariableCliTestCase(
            description="a plain integer default rejects an environment decimal",
            declaration="lookback_days = 7\n",
            environment_value="7.5",
            expected_fragments=(
                "error[P001]",
                "must be an integer, as its default is, but is set to '7.5'",
            ),
        ),
        RejectedEnvironmentVariableCliTestCase(
            description="text that isn't a number fails for an integer default",
            declaration=_INTEGER_ALLOWED,
            environment_value="seven",
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be an integer, as its default is, but is set to "
                "'seven'",
            ),
        ),
        RejectedEnvironmentVariableCliTestCase(
            description="a decimal fails for an integer default",
            declaration=_INTEGER_ALLOWED,
            environment_value="7.5",
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' must be an integer, as its default is, but is set to "
                "'7.5'",
            ),
        ),
        RejectedEnvironmentVariableCliTestCase(
            description="an integer outside allowed fails and names the value",
            declaration=_INTEGER_ALLOWED,
            environment_value="6000017",
            expected_fragments=(
                "error[P001]",
                "variable 'lookback_days' is set to 6000017, which is not one of its allowed values: "
                "7, 14, 30",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_environment_value_of_another_type_when_building_then_it_fails(
    test_case: RejectedEnvironmentVariableCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("SQB_TEST_LOOKBACK_DAYS", test_case.environment_value)
    write_files(
        project_dir=tmp_path,
        files=_FILES
        | {
            "sqlbuild_project.toml": _PROJECT_HEAD + test_case.declaration,
            "sqlbuild_local.toml": _FROM_ENVIRONMENT,
        },
    )

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), "build"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 1, output
    assert {fragment: fragment in output for fragment in test_case.expected_fragments} == (
        dict.fromkeys(test_case.expected_fragments, True)
    ), output
    assert not (tmp_path / "shop.duckdb").exists()


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
