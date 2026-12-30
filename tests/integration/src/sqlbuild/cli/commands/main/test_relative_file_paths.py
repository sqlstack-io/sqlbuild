"""Relative file paths in DuckDB SQL resolve from the project directory, wherever `sqb` runs from."""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    RelativeFilePathTestCase,
    UnspliceableFilePathTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import main, run_build
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_PROJECT_TOML: str = (
    'name = "file_shop"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "shop.duckdb"\n\n[targets.dev]\nschema = "shop"\n'
)
_HOOKS: dict[str, str] = {
    "sql/hooks/sql/attach_lookup.sql": (
        "HOOK (description \"Attach the lookup database\");\n\nATTACH 'lookup.duckdb' AS lookup\n"
    ),
    "sql/hooks/sql/detach_lookup.sql": (
        'HOOK (description "Detach the lookup database");\n\nDETACH lookup\n'
    ),
    "sql/hooks/sql/export_orders.sql": (
        'HOOK (description "Export the orders");\n\n'
        "COPY (SELECT 1 AS order_id) TO 'exports/orders.csv' (HEADER)\n"
    ),
}
_HOOKED_HEADER: str = (
    "MODEL (description 'Orders read from a file.', materialized table,\n"
    '  pre_hooks [sql("attach_lookup")],\n'
    '  post_hooks [sql("detach_lookup"), sql("export_orders")]);\n\n'
)


def _project_and_elsewhere(*, root: Path, model_sql: str) -> tuple[Path, Path]:
    """A project whose `data/orders.csv` says `project`, and a folder beside it whose own copy says `elsewhere`."""

    project: Path = root / "file_shop"
    elsewhere: Path = root / "elsewhere"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": _PROJECT_TOML,
            "data/orders.csv": "order_id,origin\n1,project\n",
            "exports/.keep": "",
            "sql/models/orders.sql": _HOOKED_HEADER + model_sql,
            **_HOOKS,
        },
    )
    write_files(
        project_dir=elsewhere,
        files={"data/orders.csv": "order_id,origin\n1,elsewhere\n", "exports/.keep": ""},
    )
    return project, elsewhere


@pytest.mark.parametrize(
    "test_case",
    [
        RelativeFilePathTestCase(
            description="read_csv",
            model_sql="SELECT order_id, origin FROM read_csv('data/orders.csv')\n",
            expected_origins=("project",),
        ),
        RelativeFilePathTestCase(
            description="a quoted file scan and a list of files",
            model_sql=(
                "SELECT origin FROM 'data/orders.csv'\n"
                "UNION ALL SELECT origin FROM read_csv(['data/orders.csv'])\n"
            ),
            expected_origins=("project", "project"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqb_runs_from_another_folder_when_building_then_files_resolve_from_the_project(
    test_case: RelativeFilePathTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project, elsewhere = _project_and_elsewhere(root=tmp_path, model_sql=test_case.model_sql)
    monkeypatch.chdir(elsewhere)

    exit_code, output = run_build(project_dir=project, flags=(), capsys=capsys)

    assert exit_code == 0, output
    with duckdb.connect(str(project / "shop.duckdb"), read_only=True) as connection:
        origins: list[tuple[str]] = connection.execute("SELECT origin FROM shop.orders").fetchall()
    assert tuple(row[0] for row in origins) == test_case.expected_origins
    assert (project / "exports" / "orders.csv").is_file()
    assert not (elsewhere / "exports" / "orders.csv").exists()
    assert (project / "lookup.duckdb").is_file()
    assert not (elsewhere / "lookup.duckdb").exists()
    compiled: str = "".join(
        path.read_text(encoding="utf-8") for path in (project / "target").rglob("orders.sql")
    )
    assert "'data/orders.csv'" in compiled
    assert str(project) not in compiled


def test_given_sqb_runs_from_another_folder_when_querying_a_file_then_it_reads_the_projects_copy(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    project, elsewhere = _project_and_elsewhere(root=tmp_path, model_sql="SELECT 1 AS order_id\n")
    monkeypatch.chdir(elsewhere)
    _ = capsys.readouterr()

    exit_code: int = main(
        ["--project-dir", str(project), "query", "--json", "SELECT origin FROM 'data/orders.csv'"]
    )

    out, err = capsys.readouterr()
    assert exit_code == 0, out + err
    assert '"project"' in out, out
    assert '"elsewhere"' not in out, out


@pytest.mark.parametrize(
    "test_case",
    [
        UnspliceableFilePathTestCase(
            description="a path built by concatenation",
            model_sql="SELECT * FROM read_csv('data/' || 'orders.csv')\n",
            refused="'data/' || 'orders.csv'",
        ),
        UnspliceableFilePathTestCase(
            description="a path read from a variable",
            model_sql="SELECT * FROM read_csv(getvariable('orders_file'))\n",
            refused="getvariable('orders_file')",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_file_path_built_by_an_expression_when_compiling_then_p030_names_the_model_and_remedy(
    test_case: UnspliceableFilePathTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project, _ = _project_and_elsewhere(root=tmp_path, model_sql=test_case.model_sql)
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(project), "--no-color", "compile"])

    output: str = "".join(capsys.readouterr())
    assert exit_code != 0, output
    assert "P030" in output, output
    assert "orders" in output, output
    assert (
        "write the path as a string literal relative to the project root, or as an absolute path"
        in output
    ), output


def test_given_a_relative_file_path_when_compiling_then_the_report_says_where_it_resolves(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project, _ = _project_and_elsewhere(
        root=tmp_path, model_sql="SELECT origin FROM read_csv('data/orders.csv')\n"
    )
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(project), "--no-color", "compile"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 0, output
    assert (
        "File paths: relative paths in compiled SQL resolve from the project directory when they run"
        in output
    ), output
