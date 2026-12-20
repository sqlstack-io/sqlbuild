"""Running `sqb metrics` on a copy of the semantic-layer fixture."""

from __future__ import annotations

import subprocess
from pathlib import Path

import duckdb

from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import semantic_layer_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

PROJECT_FILE: str = "sqlbuild_project.toml"
DATABASE_FILE: str = "storage/semantic_layer.db"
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


def built_project(tmp_path: Path) -> Path:
    """The semantic-layer fixture under `tmp_path`, built into its DuckDB database."""

    project_dir: Path = semantic_layer_project(tmp_path, PROJECT_FILE, ("", ""))
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert built.returncode == 0, built.stdout + built.stderr
    return project_dir


def parquet_rows(path: Path) -> list[tuple[object, ...]]:
    """The rows of the Parquet file at `path`, in file order."""

    with duckdb.connect() as connection:
        return connection.execute("SELECT * FROM read_parquet(?)", [str(path)]).fetchall()
