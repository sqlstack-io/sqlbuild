"""Variables stay string values in every layer that sets them.

The project file, its targets, the local file and `--vars` set plain string values, including
for variables named like declaration keys. Every other value type is a config error, except the
project file's own `[vars.<name>]` table, which these cases leave out.
"""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    RejectedVariableValueCliTestCase,
    VariableValueCliTestCase,
)

_PROJECT_HEAD: str = (
    'name = "shop"\n'
    'adapter = "duckdb"\n'
    'default_target = "dev"\n\n'
    "[connections.local]\n"
    'database = "shop.duckdb"\n\n'
    "[targets.dev]\n"
    'schema = "dev"\n'
)
_PROJECT_TOML: str = (
    _PROJECT_HEAD + '\n[vars]\nlookback_days = "7"\ndefault = "seven"\n'
    'description = "orders"\nallowed = "7, 14"\n'
)
_PROJECT_REJECTION: str = "sqlbuild_project.toml expected string value for 'lookback_days'"
_LOCAL_REJECTION: str = "sqlbuild_local.toml expected string value for 'lookback_days'"
_MODEL_SQL: str = (
    'MODEL (description "Orders.", materialized table);\n\n'
    "SELECT @@lookback_days AS lookback_days, '@@default' AS fallback, "
    "'@@description' AS label, '@@allowed' AS allowed\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        VariableValueCliTestCase(
            description="project values, including names like declaration keys",
            local_toml="",
            argv=("build",),
            expected_order_rows=((7, "seven", "orders", "7, 14"),),
        ),
        VariableValueCliTestCase(
            description="a local value replaces the project value",
            local_toml='[vars]\nlookback_days = "14"\ndefault = "fourteen"\n',
            argv=("build",),
            expected_order_rows=((14, "fourteen", "orders", "7, 14"),),
        ),
        VariableValueCliTestCase(
            description="a local target value replaces the project value",
            local_toml='[targets.dev.vars]\nlookback_days = "30"\nallowed = "30"\n',
            argv=("build",),
            expected_order_rows=((30, "seven", "orders", "30"),),
        ),
        VariableValueCliTestCase(
            description="a command-line value replaces the local value",
            local_toml='[vars]\nlookback_days = "14"\n',
            argv=("build", "--vars", '{"lookback_days": "60", "description": "recent orders"}'),
            expected_order_rows=((60, "seven", "recent orders", "7, 14"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_string_variables_when_building_then_each_layer_sets_the_value(
    test_case: VariableValueCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    (tmp_path / "sql" / "models").mkdir(parents=True)
    _ = (tmp_path / "sqlbuild_project.toml").write_text(_PROJECT_TOML, encoding="utf-8")
    _ = (tmp_path / "sqlbuild_local.toml").write_text(test_case.local_toml, encoding="utf-8")
    _ = (tmp_path / "sql" / "models" / "orders.sql").write_text(_MODEL_SQL, encoding="utf-8")

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), *test_case.argv])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 0, output
    with duckdb.connect(str(tmp_path / "shop.duckdb"), read_only=True) as connection:
        rows: list[tuple[object, ...]] = connection.sql("SELECT * FROM dev.orders").fetchall()
    assert tuple(rows) == test_case.expected_order_rows


@pytest.mark.parametrize(
    "test_case",
    [
        RejectedVariableValueCliTestCase(
            description="a project integer",
            project_toml_tail="\n[vars]\nlookback_days = 7\n",
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project boolean",
            project_toml_tail="\n[vars]\nlookback_days = true\n",
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project float",
            project_toml_tail="\n[vars]\nlookback_days = 7.5\n",
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project date",
            project_toml_tail="\n[vars]\nlookback_days = 2026-12-14\n",
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project array",
            project_toml_tail='\n[vars]\nlookback_days = ["7"]\n',
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project target integer",
            project_toml_tail="\n[targets.dev.vars]\nlookback_days = 14\n",
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a project target table",
            project_toml_tail='\n[targets.dev.vars.lookback_days]\ndefault = "7"\n',
            local_toml="",
            expected_message=_PROJECT_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a local integer",
            project_toml_tail="",
            local_toml="[vars]\nlookback_days = 30\n",
            expected_message=_LOCAL_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a local table",
            project_toml_tail="",
            local_toml='[vars.lookback_days]\ndefault = "7"\n',
            expected_message=_LOCAL_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a local target array",
            project_toml_tail="",
            local_toml='[targets.dev.vars]\nlookback_days = ["7"]\n',
            expected_message=_LOCAL_REJECTION,
        ),
        RejectedVariableValueCliTestCase(
            description="a local target table",
            project_toml_tail="",
            local_toml='[targets.dev.vars.lookback_days]\ndefault = "7"\n',
            expected_message=_LOCAL_REJECTION,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_variable_that_is_not_a_string_when_building_then_config_load_fails(
    test_case: RejectedVariableValueCliTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    (tmp_path / "sql" / "models").mkdir(parents=True)
    project_toml: str = _PROJECT_HEAD + test_case.project_toml_tail
    _ = (tmp_path / "sqlbuild_project.toml").write_text(project_toml, encoding="utf-8")
    _ = (tmp_path / "sqlbuild_local.toml").write_text(test_case.local_toml, encoding="utf-8")
    _ = (tmp_path / "sql" / "models" / "orders.sql").write_text(_MODEL_SQL, encoding="utf-8")

    exit_code: int = main(["--no-color", "--project-dir", str(tmp_path), "build"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 1, output
    assert "error[D001]" in output
    assert test_case.expected_message in output
    assert not (tmp_path / "shop.duckdb").exists()


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
