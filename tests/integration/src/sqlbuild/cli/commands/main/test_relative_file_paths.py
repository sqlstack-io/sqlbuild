"""Relative file paths in DuckDB SQL resolve from the project directory, wherever `sqb` runs from."""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    DbtProfileFilePathTestCase,
    RelativeFileCompileNoteTestCase,
    RelativeFilePathTestCase,
    RelativeFileQueryTestCase,
    SearchedFilePathTestCase,
    UnspliceableFilePathTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    main,
    relative_file_project,
    run_build,
)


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
    project, elsewhere = relative_file_project(root=tmp_path, model_sql=test_case.model_sql)
    monkeypatch.chdir(elsewhere)

    exit_code, output = run_build(project_dir=project, flags=(), capsys=capsys)

    assert exit_code == 0, output
    with duckdb.connect(str(project / "shop.duckdb"), read_only=True) as connection:
        origins: list[tuple[str]] = connection.execute("SELECT origin FROM mart.orders").fetchall()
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


@pytest.mark.parametrize(
    "test_case",
    [
        RelativeFileQueryTestCase(
            description="a quoted file scan",
            sql="SELECT origin FROM 'data/orders.csv'",
            expected_origin='"project"',
            expected_absent_origin='"elsewhere"',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqb_runs_from_another_folder_when_querying_a_file_then_it_reads_the_projects_copy(
    test_case: RelativeFileQueryTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project, elsewhere = relative_file_project(root=tmp_path, model_sql="SELECT 1 AS order_id\n")
    monkeypatch.chdir(elsewhere)
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(project), "query", "--json", test_case.sql])

    out, err = capsys.readouterr()
    assert exit_code == 0, out + err
    assert test_case.expected_origin in out, out
    assert test_case.expected_absent_origin not in out, out


@pytest.mark.parametrize(
    "test_case",
    [
        UnspliceableFilePathTestCase(
            description="a path built by concatenation",
            model_sql="SELECT * FROM read_csv('data/' || 'orders.csv')\n",
            expected_refused="'data/' || 'orders.csv'",
        ),
        UnspliceableFilePathTestCase(
            description="a path read from a variable",
            model_sql="SELECT * FROM read_csv(getvariable('orders_file'))\n",
            expected_refused="getvariable('orders_file')",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_file_path_built_by_an_expression_when_compiling_then_p030_names_the_model_and_remedy(
    test_case: UnspliceableFilePathTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project, _ = relative_file_project(root=tmp_path, model_sql=test_case.model_sql)
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(project), "--no-color", "compile"])

    output: str = "".join(capsys.readouterr())
    assert exit_code != 0, output
    assert "P030" in output, output
    assert "orders" in output, output
    assert test_case.expected_refused in output, output
    assert (
        "write the path as a string literal relative to the project root, or as an absolute path"
        in output
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        RelativeFileCompileNoteTestCase(
            description="a model reading a relative file",
            model_sql="SELECT origin FROM read_csv('data/orders.csv')\n",
            expected_note=True,
        ),
        RelativeFileCompileNoteTestCase(
            description="a model reading no file",
            model_sql="SELECT 1 AS order_id\n",
            expected_note=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_relative_file_path_when_compiling_then_the_report_says_where_it_resolves(
    test_case: RelativeFileCompileNoteTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project, _ = relative_file_project(root=tmp_path, model_sql=test_case.model_sql)
    _ = capsys.readouterr()

    exit_code: int = main(["--project-dir", str(project), "--no-color", "compile"])

    output: str = "".join(capsys.readouterr())
    assert exit_code == 0, output
    assert (
        "File paths: relative paths in compiled SQL resolve from the project directory when they run"
        in output
    ) is test_case.expected_note, output


@pytest.mark.parametrize(
    "test_case",
    [
        SearchedFilePathTestCase(
            description="a literal path DuckDB finds on its search path",
            model_sql="SELECT origin FROM read_csv('orders.csv')\n",
            expected_origins=("project",),
        ),
        SearchedFilePathTestCase(
            description="a path built by an expression, which P030 would refuse without it",
            model_sql="SELECT origin FROM read_csv('orders' || '.csv')\n",
            expected_origins=("project",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_duckdbs_file_search_path_when_building_from_another_folder_then_paths_stay_relative_and_compile_allows_them(
    test_case: SearchedFilePathTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project, elsewhere = relative_file_project(
        root=tmp_path,
        model_sql=test_case.model_sql,
        project_toml_tail='\n[connection.settings]\nfile_search_path = "{project}/data"\n',
    )
    monkeypatch.chdir(elsewhere)

    exit_code, output = run_build(project_dir=project, flags=(), capsys=capsys)

    assert exit_code == 0, output
    assert "P030" not in output, output
    with duckdb.connect(str(project / "shop.duckdb"), read_only=True) as connection:
        origins: list[tuple[str]] = connection.execute("SELECT origin FROM mart.orders").fetchall()
    assert tuple(row[0] for row in origins) == test_case.expected_origins
    _ = capsys.readouterr()
    compile_exit: int = main(["--project-dir", str(project), "--no-color", "compile"])
    compiled: str = "".join(capsys.readouterr())
    assert compile_exit == 0, compiled
    assert "File paths: relative paths" not in compiled, compiled


@pytest.mark.parametrize(
    "test_case",
    [
        DbtProfileFilePathTestCase(
            description="a profile setting file_search_path keeps the paths for DuckDB to search",
            profile_settings="      settings:\n        file_search_path: '{project}/data'\n",
            model_sql="SELECT origin FROM read_csv('orders.csv')\n",
            expected_origins=("project",),
        ),
        DbtProfileFilePathTestCase(
            description="a profile without file_search_path resolves them from the project",
            profile_settings="",
            model_sql="SELECT origin FROM read_csv('data/orders.csv')\n",
            expected_origins=("project",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_dbt_profile_connection_when_building_from_another_folder_then_its_merged_settings_decide(
    test_case: DbtProfileFilePathTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project, elsewhere = relative_file_project(root=tmp_path, model_sql=test_case.model_sql)
    profiles: Path = tmp_path / "profiles"
    project_toml: Path = project / "sqlbuild_project.toml"
    project_toml.write_text(
        project_toml.read_text(encoding="utf-8").replace(
            "[connection]\n",
            '[connection]\nsource = "dbt_profile"\nprofile = "shop"\ntarget = "dev"\n'
            f'profiles_dir = "{profiles.as_posix()}"\n',
        ),
        encoding="utf-8",
    )
    profiles.mkdir()
    (profiles / "profiles.yml").write_text(
        "shop:\n  target: dev\n  outputs:\n    dev:\n      type: duckdb\n"
        "      path: shop.duckdb\n" + test_case.profile_settings.format(project=project.as_posix()),
        encoding="utf-8",
    )
    monkeypatch.chdir(elsewhere)

    exit_code, output = run_build(project_dir=project, flags=(), capsys=capsys)

    assert exit_code == 0, output
    with duckdb.connect(str(project / "shop.duckdb"), read_only=True) as connection:
        origins: list[tuple[str]] = connection.execute("SELECT origin FROM mart.orders").fetchall()
    assert tuple(row[0] for row in origins) == test_case.expected_origins
