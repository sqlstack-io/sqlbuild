from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from textwrap import dedent
from typing import Any

import duckdb
import pytest
from _pytest.capture import CaptureResult

from sqlbuild._native import run_cli as main
from sqlbuild.integrations.dagster import SqlBuildDagsterTranslator
from sqlbuild.integrations.dagster._helpers.assets import build_asset_specs

DATABASE_FILE: str = "shop.duckdb"


@dataclass(frozen=True)
class CliRun:
    """One in-process sqb run: its exit code, combined output and standard output."""

    exit_code: int
    output: str
    stdout: str


def write_project(
    *,
    root: Path,
    sources_yml: str,
    models: dict[str, str],
    files: tuple[tuple[str, str], ...] = (),
) -> Path:
    """A DuckDB project reading `root / "landing"` as connection `landing`, with `files` added."""

    project_dir: Path = root / "project"
    landing: Path = root / "landing" / "orders"
    landing.mkdir(parents=True, exist_ok=True)
    (project_dir / "sql" / "sources").mkdir(parents=True)
    (project_dir / "sql" / "models").mkdir(parents=True)
    (project_dir / "sqlbuild_project.toml").write_text(
        dedent(
            f"""
            name = "shop_project"
            adapter = "duckdb"
            default_target = "dev"

            [connections.local]
            database = "{DATABASE_FILE}"

            [connections.landing]
            kind = "filesystem"
            root = "{(root / "landing").as_posix()}"

            [targets.dev]
            connection = "local"
            schema = "dev"
            loader_schema = "raw"
            """
        ).lstrip()
    )
    (project_dir / "sql" / "sources" / "shop.yml").write_text(sources_yml)
    for name, sql in models.items():
        (project_dir / "sql" / "models" / f"{name}.sql").write_text(sql)
    for relative_path, text in files:
        path: Path = project_dir / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return project_dir


def land_file(*, root: Path, name: str, text: str) -> None:
    """Put one CSV file where the load reads orders from."""

    (root / "landing" / "orders" / name).write_text(text)


def run_sqb(
    *, project_dir: Path, args: tuple[str, ...], capsys: pytest.CaptureFixture[str]
) -> CliRun:
    """Run sqb in-process and capture combined output."""

    _ = capsys.readouterr()
    exit_code: int = main(["--project-dir", str(project_dir), "--no-color", *args])
    captured: CaptureResult[str] = capsys.readouterr()
    return CliRun(exit_code=exit_code, output=captured.out + captured.err, stdout=captured.out)


def query(*, project_dir: Path, sql: str) -> list[tuple[Any, ...]]:
    """Rows of `sql` in the project's DuckDB database."""

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / DATABASE_FILE))
    try:
        return connection.sql(sql).fetchall()
    finally:
        connection.close()


def dagster_key_path(node: Mapping[str, Any]) -> tuple[str, ...]:
    """The Dagster asset key path of one SQLBuild DAG node."""

    return tuple(SqlBuildDagsterTranslator().get_asset_key(node).path)


def dagster_dependencies(
    dag: Mapping[str, Any],
) -> dict[tuple[str, ...], frozenset[tuple[str, ...]]]:
    """Each Dagster asset spec of `dag` by its key path, with the key paths it depends on."""

    dependencies: dict[tuple[str, ...], frozenset[tuple[str, ...]]] = {}
    for spec in build_asset_specs(dag=dag, translator=SqlBuildDagsterTranslator()):
        dependencies[tuple(spec.key.path)] = frozenset(
            tuple(dep.asset_key.path) for dep in spec.deps
        )
    return dependencies


def files_load(*, table_name: str, source: str, table: str = "", columns: str = "") -> str:
    """A files load appending `orders/` into `table_name`, filling source `source`."""

    table_line: str = f"    table: {table}\n" if table else ""
    return (
        "load:\n  name: shop\n  kind: files\n  connection: landing\n  path: orders/\n"
        f"  format: csv\n  write_strategy: append\n  table_name: {table_name}\n"
        f"sources:\n  - name: {source}\n    description: Order totals\n{table_line}{columns}"
    )


def managed_source(source: str, columns: str = "") -> str:
    """A managed source filled by the `@loader` of the same name."""

    return (
        f"sources:\n  - name: {source}\n    description: Order totals\n    managed: true\n{columns}"
    )


def loader_file(name: str, rows: list[dict[str, Any]]) -> tuple[str, str]:
    """The `@loader` file of `name`, yielding `rows` as spelled."""

    return (
        f"python/nodes/loaders/{name}/loader.py",
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='append')\n"
        f"def {name}(ctx):\n"
        "    '''Rows another tool used to load, spelled as the source spells them.'''\n"
        f"    return {rows!r}\n",
    )
