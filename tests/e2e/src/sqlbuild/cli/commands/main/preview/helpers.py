"""Projects built differently per target, and the preview document reduced for comparison."""

from __future__ import annotations

import json
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path
from textwrap import dedent

from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    run_sqb,
)

PROJECT_TOML: str = dedent(
    """
    name = "orders_preview"
    adapter = "duckdb"
    default_target = "dev"

    [connections.local]
    database = "warehouse.duckdb"

    [targets.dev]
    connection = "local"
    schema = "dev"
    defer_preview_to = "prod"

    [targets.qa]
    connection = "local"
    schema = "qa"

    [targets.prod]
    connection = "local"
    schema = "prod"

    [targets.staging]
    connection = "local"
    schema = "staging"
    """
).lstrip()
TABLE_HEADER: str = "MODEL (description 'Synthetic rows.', materialized table);\n\n"
VIEW_HEADER: str = "MODEL (description 'Synthetic rows.', materialized view);\n\n"
MODELS: dict[str, str] = {
    "sql/models/orders.sql": TABLE_HEADER
    + "SELECT range AS order_id, range % 3 AS customer_id FROM range(10)\n",
    "sql/models/customers.sql": TABLE_HEADER
    + "SELECT range AS customer_id, 'customer ' || range AS name FROM range(3)\n",
    "sql/models/order_names.sql": VIEW_HEADER
    + 'SELECT o.order_id, c.name FROM __ref("orders") AS o '
    + 'JOIN __ref("customers") AS c USING (customer_id) ORDER BY o.order_id\n',
}
GUARDED_MODEL: str = (
    VIEW_HEADER + "SELECT CASE WHEN range < 100000 THEN range "
    "ELSE error('read past the preview limit') END AS order_id FROM range(1000000)\n"
)
RELATION: re.Pattern[str] = re.compile(r"\b(?:dev|qa|prod|staging)\.\w+")


@dataclass(frozen=True)
class PreviewOutcome:
    """What one `sqb preview --json` printed, reduced to what the tests compare."""

    unbuilt: tuple[str, ...]
    read_from: dict[str, object] | None
    order_ids: tuple[int, ...]
    relations: tuple[str, ...]


def built_project(tmp_path: Path) -> Path:
    """Prod keeps 2 orders and staging 4; dev built only `customers`; qa nothing."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders_preview",
        repo_files={"sqlbuild_project.toml": PROJECT_TOML, **MODELS},
    )
    for command in (
        ("build", "--target", "prod"),
        ("build", "--target", "staging"),
        ("build", "--target", "dev", "--select", "customers"),
    ):
        built: subprocess.CompletedProcess[str] = run_sqb(command=command, project_dir=project_dir)
        assert built.returncode == 0, built.stderr
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "DELETE FROM prod.orders WHERE order_id >= 2;"
            " DELETE FROM staging.orders WHERE order_id >= 4"
        ),
    )
    return project_dir


def guarded_project(tmp_path: Path) -> Path:
    """A view whose 100,001st row raises, so reading past 100,000 rows fails the query."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders_preview",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/models/guarded_orders.sql": GUARDED_MODEL,
        },
    )


def preview_outcome(stdout: str) -> PreviewOutcome:
    """The unbuilt upstreams, where they were read, the first column and the relations read."""

    document: dict[str, object] = json.loads(stdout)
    rows: list[list[object]] = document.get("rows", [])
    return PreviewOutcome(
        unbuilt=tuple(document.get("unbuilt", ())),
        read_from=document.get("read_from"),
        order_ids=tuple(row[0] for row in rows),
        relations=tuple(sorted(RELATION.findall(str(document.get("sql", ""))))),
    )
