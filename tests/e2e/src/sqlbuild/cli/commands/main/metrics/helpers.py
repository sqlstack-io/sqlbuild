"""Running `sqb metrics` on a copy of the semantic-layer fixture."""

from __future__ import annotations

import hashlib
import subprocess
from pathlib import Path

import duckdb

from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import semantic_layer_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

PROJECT_FILE: str = "sqlbuild_project.toml"
DATABASE_FILE: str = "storage/semantic_layer.db"
VARS_DATABASE: tuple[str, str] = (
    '[connections.local]\ndatabase = "storage/semantic_layer.db"',
    '[vars]\ndb = "semantic_layer"\n\n[connections.local]\ndatabase = "storage/${db}.db"',
)
QA_TARGET: str = '[targets.qa]\nconnection = "local"\nschema = "qa"\n\n[semantic]'
METRICS_FILE: str = "semantic/metrics.toml"
COMPILE_QUERY: tuple[str, ...] = (
    "compile",
    "--metrics",
    "total_revenue",
    "--group-by",
    "fct_orders__status",
)


def run_metrics(project_dir: Path, command: tuple[str, ...]) -> subprocess.CompletedProcess[str]:
    """`sqb metrics <command>` on `project_dir`, run there so relative paths land in it."""

    return run_sqb(
        command=("--no-color", "metrics", *command),
        project_dir=project_dir,
        working_dir=project_dir,
    )


def built_project(
    tmp_path: Path, build: tuple[str, ...] = ("build",), connection: tuple[str, str] = ("", "")
) -> Path:
    """The semantic-layer fixture under `tmp_path` with a `qa` target and `connection` applied to
    its project file, built by `sqb <build>`."""

    project_dir: Path = semantic_layer_project(tmp_path, PROJECT_FILE, ("[semantic]", QA_TARGET))
    project_file: Path = project_dir / PROJECT_FILE
    old, new = connection
    project_file.write_text(
        project_file.read_text(encoding="utf-8").replace(old, new), encoding="utf-8"
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *build), project_dir=project_dir
    )
    assert built.returncode == 0, built.stdout + built.stderr
    return project_dir


def database_digest(project_dir: Path) -> str:
    """The SHA-256 of the project's DuckDB database file."""

    return hashlib.sha256((project_dir / DATABASE_FILE).read_bytes()).hexdigest()


def parquet_rows(path: Path) -> list[tuple[object, ...]]:
    """The rows of the Parquet file at `path`, in file order."""

    with duckdb.connect() as connection:
        return connection.execute("SELECT * FROM read_parquet(?)", [str(path)]).fetchall()
