"""Every layer that sets a variable takes the same value types.

The project file, its targets, the local file and `--vars` set text, integers, decimals, booleans,
lists and tables, including for variables named like declaration keys; the project file sets a
table through its declaration's default. A TOML date or time is a config error in every layer,
because no other layer can set one.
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
    _PROJECT_HEAD + '\n[vars]\nlookback_days = 7\nrate = 1.5\ndefault = "seven"\n'
    'description = "orders"\nallowed = "7, 14"\n\n'
    '[vars.flags]\ndefault = { full = true, regions = ["eu"] }\n'
)
_REJECTION: str = "variable 'lookback_days' can't be a date or time"
_MODEL_SQL: str = (
    'MODEL (description "Orders.", materialized table);\n\n'
    "SELECT @@lookback_days AS lookback_days, @@rate AS rate, '@@default' AS fallback, "
    "'@@description' AS label, '@@allowed' AS allowed\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        VariableValueCliTestCase(
            description="project values of each type, including names like declaration keys",
            local_toml="",
            argv=("build",),
            expected_order_rows=((7, 1.5, "seven", "orders", "7, 14"),),
        ),
        VariableValueCliTestCase(
            description="local values replace the project values",
            local_toml='[vars]\nlookback_days = 14\nrate = 2\ndefault = "fourteen"\n',
            argv=("build",),
            expected_order_rows=((14, 2, "fourteen", "orders", "7, 14"),),
        ),
        VariableValueCliTestCase(
            description="local target values, a table among them, replace the project values",
            local_toml=(
                '[targets.dev.vars]\nlookback_days = 30\nallowed = "30"\nflags = { full = false }\n'
            ),
            argv=("build",),
            expected_order_rows=((30, 1.5, "seven", "orders", "30"),),
        ),
        VariableValueCliTestCase(
            description="command-line values replace the local values",
            local_toml="[vars]\nlookback_days = 14\n",
            argv=(
                "build",
                "--vars",
                '{"lookback_days": 60, "rate": 0.25, "description": "recent orders"}',
            ),
            expected_order_rows=((60, 0.25, "seven", "recent orders", "7, 14"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_typed_variables_when_building_then_each_layer_sets_the_value(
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
            description="a project date",
            project_toml_tail="\n[vars]\nlookback_days = 2026-12-14\n",
            local_toml="",
            expected_message=f"sqlbuild_project.toml:12 {_REJECTION}",
        ),
        RejectedVariableValueCliTestCase(
            description="a project date-time inside a list",
            project_toml_tail="\n[vars]\nlookback_days = [2026-12-14T08:00:00Z]\n",
            local_toml="",
            expected_message=f"sqlbuild_project.toml:12 {_REJECTION}",
        ),
        RejectedVariableValueCliTestCase(
            description="a project declaration's date default",
            project_toml_tail="\n[vars.lookback_days]\ndefault = 2026-12-14\n",
            local_toml="",
            expected_message=f"sqlbuild_project.toml:11 {_REJECTION}",
        ),
        RejectedVariableValueCliTestCase(
            description="a project target time",
            project_toml_tail="\n[targets.dev.vars]\nlookback_days = 08:00:00\n",
            local_toml="",
            expected_message=f"sqlbuild_project.toml:12 {_REJECTION}",
        ),
        RejectedVariableValueCliTestCase(
            description="a local date",
            project_toml_tail="",
            local_toml="[vars]\nlookback_days = 2026-12-14\n",
            expected_message=f"sqlbuild_local.toml:2 {_REJECTION}",
        ),
        RejectedVariableValueCliTestCase(
            description="a local target date inside a table",
            project_toml_tail="",
            local_toml="[targets.dev.vars.lookback_days]\nsince = 2026-12-14\n",
            expected_message=f"sqlbuild_local.toml:1 {_REJECTION}",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_date_or_time_variable_when_building_then_config_load_fails(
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
