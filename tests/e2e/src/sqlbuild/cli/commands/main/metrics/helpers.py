"""Running `sqb metrics` on a copy of the semantic-layer fixture."""

from __future__ import annotations

import hashlib
import subprocess
from collections.abc import Callable
from decimal import Decimal
from pathlib import Path

import duckdb

from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import semantic_layer_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, run_sqb

PROJECT_FILE: str = "sqlbuild_project.toml"
SHOP_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/semantic_shop"
SHOP_DATABASE_FILE: str = "storage/semantic_shop.db"
DATABASE_FILE: str = "storage/semantic_layer.db"
VARS_DATABASE: tuple[str, str] = (
    '[connections.local]\ndatabase = "storage/semantic_layer.db"',
    '[vars]\ndb = "semantic_layer"\n\n[connections.local]\ndatabase = "storage/${db}.db"',
)
QA_TARGET: str = '[targets.qa]\nconnection = "local"\nschema = "qa"\n\n[semantic]'
METRICS_FILE: str = "semantic/metrics.toml"
EXPORTS_FILE: str = "semantic/views/exports.toml"
# Two exports into schema `bi`: paid revenue and orders by country as a table, and paid revenue by
# month as a view. The target keeps each model's own schema, so the exports land in `bi`.
EXPORT_VIEWS: str = """[semantic_view.country_revenue]
metrics = ["total_revenue", "order_count"]
dimensions = ["dim_users__country"]
export = { materialized = "table", schema = "bi" }

[semantic_view.monthly_revenue]
metrics = ["total_revenue"]
dimensions = ["metric_time__month"]
export = { materialized = "view", schema = "bi" }
"""
PRESERVED_SCHEMAS: tuple[str, str] = (
    'schema = "main"\n',
    'schema = "preserve"\n\n[defaults]\nschema = "main"\n',
)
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


def exporting_project(tmp_path: Path, views: str = EXPORT_VIEWS) -> Path:
    """The semantic-layer fixture under `tmp_path` with `views` in a semantic file, on a target that
    keeps each model's own schema."""

    project_dir: Path = semantic_layer_project(tmp_path, PROJECT_FILE, PRESERVED_SCHEMAS)
    (project_dir / EXPORTS_FILE).write_text(views, encoding="utf-8")
    return project_dir


def built(project_dir: Path, command: tuple[str, ...] = ("build",)) -> str:
    """`sqb <command>` on `project_dir`, which must succeed; its stdout."""

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *command), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout


def exported(project_dir: Path, relation: str) -> tuple[str, list[tuple[object, ...]]]:
    """The table type of `bi.<relation>` in the project's database, and its rows in order."""

    with duckdb.connect(str(project_dir / DATABASE_FILE), read_only=True) as connection:
        kind: tuple[object, ...] | None = connection.execute(
            "SELECT table_type FROM information_schema.tables "
            "WHERE table_schema = 'bi' AND table_name = ?",
            [relation],
        ).fetchone()
        assert kind is not None, f"bi.{relation} was not built"
        rows: list[tuple[object, ...]] = connection.execute(
            f'SELECT * FROM bi."{relation}" ORDER BY ALL'
        ).fetchall()
    return str(kind[0]), rows


def shop_rows(project_dir: Path, sql: str) -> list[tuple[object, ...]]:
    """The rows `sql` reads from the built shop, compared as `comparable` rows."""

    with duckdb.connect(str(project_dir / SHOP_DATABASE_FILE), read_only=True) as connection:
        return comparable(connection.execute(sql).fetchall())


def comparable(rows: list[tuple[object, ...]]) -> list[tuple[object, ...]]:
    """`rows` sorted, with each DECIMAL or DOUBLE as a float rounded to 6 places, so a sum read as a
    DECIMAL and the same sum as a DOUBLE compare equal."""

    return sorted(map(_comparable_row, rows), key=repr)


def _comparable_row(row: tuple[object, ...]) -> tuple[object, ...]:
    return tuple(_NORMALIZERS.get(type(value), _unchanged)(value) for value in row)


def _rounded(value: object) -> object:
    return round(float(str(value)), 6)


def _unchanged(value: object) -> object:
    return value


_NORMALIZERS: dict[type, Callable[[object], object]] = {Decimal: _rounded, float: _rounded}
