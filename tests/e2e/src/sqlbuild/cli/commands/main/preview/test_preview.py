"""`sqb preview` runs one model's query read-only, its row limit placed in the query."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.preview._test_types import PreviewReadTestCase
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
MODELS: dict[str, str] = {
    "sql/models/orders.sql": (
        "MODEL (description 'Synthetic rows.', materialized table);\n\n"
        "SELECT range AS order_id, range % 3 AS customer_id FROM range(10)\n"
    ),
    "sql/models/customers.sql": (
        "MODEL (description 'Synthetic rows.', materialized table);\n\n"
        "SELECT range AS customer_id, 'customer ' || range AS name FROM range(3)\n"
    ),
    "sql/models/order_names.sql": (
        "MODEL (description 'Synthetic rows.', materialized view);\n\n"
        'SELECT o.order_id, c.name FROM __ref("orders") AS o '
        'JOIN __ref("customers") AS c USING (customer_id) ORDER BY o.order_id\n'
    ),
}


def _built_project(tmp_path: Path) -> Path:
    """Prod and staging fully built with different orders; dev built only `customers`; qa built nothing."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders_preview",
        repo_files={"sqlbuild_project.toml": PROJECT_TOML, **MODELS},
    )
    command: tuple[str, ...]
    for command in (
        ("build", "--target", "prod"),
        ("build", "--target", "staging"),
        ("build", "--target", "dev", "--select", "customers"),
    ):
        built: subprocess.CompletedProcess[str] = run_sqb(
            command=command, project_dir=project_dir
        )
        assert built.returncode == 0, built.stderr
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="DELETE FROM prod.orders WHERE order_id >= 2; DELETE FROM staging.orders WHERE order_id >= 4",
    )
    return project_dir


@pytest.mark.parametrize(
    "test_case",
    (
        PreviewReadTestCase(
            description="a target without defer_preview_to names its unbuilt upstreams",
            command=("preview", "order_names", "--target", "qa", "--json"),
            expected_returncode=1,
            expected_unbuilt=("customers", "orders"),
            expected_read_from=None,
            expected_order_ids=None,
            expected_sql_fragments=(),
        ),
        PreviewReadTestCase(
            description="defer_preview_to reads the unbuilt upstream there and the built one locally",
            command=("preview", "order_names", "--json"),
            expected_returncode=0,
            expected_unbuilt=None,
            expected_read_from={"target": "prod", "models": ["orders"]},
            expected_order_ids=(0, 1),
            expected_sql_fragments=("prod.orders", "dev.customers"),
        ),
        PreviewReadTestCase(
            description="--defer-to overrides defer_preview_to",
            command=("preview", "order_names", "--defer-to", "staging", "--json"),
            expected_returncode=0,
            expected_unbuilt=None,
            expected_read_from={"target": "staging", "models": ["orders"]},
            expected_order_ids=(0, 1, 2, 3),
            expected_sql_fragments=("staging.orders", "dev.customers"),
        ),
        PreviewReadTestCase(
            description="--defer-to gives a target without the setting somewhere to read",
            command=("preview", "order_names", "--target", "qa", "--defer-to", "staging", "--json"),
            expected_returncode=0,
            expected_unbuilt=None,
            expected_read_from={"target": "staging", "models": ["customers", "orders"]},
            expected_order_ids=(0, 1, 2, 3),
            expected_sql_fragments=("staging.orders", "staging.customers"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_targets_built_differently_when_previewing_then_upstreams_are_read_where_they_are_built(
    tmp_path: Path,
    test_case: PreviewReadTestCase,
) -> None:
    project_dir: Path = _built_project(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == test_case.expected_returncode, result.stderr
    document: dict[str, object] = json.loads(result.stdout)
    assert document.get("unbuilt") == (
        None if test_case.expected_unbuilt is None else list(test_case.expected_unbuilt)
    )
    assert document.get("read_from") == test_case.expected_read_from
    rows: object = document.get("rows")
    assert (None if rows is None else tuple(row[0] for row in rows)) == (
        test_case.expected_order_ids
    )
    fragment: str
    for fragment in test_case.expected_sql_fragments:
        assert fragment in str(document["sql"])


def test_given_an_unbuilt_upstream_when_previewing_as_text_then_the_error_names_it_and_both_fixes(
    tmp_path: Path,
) -> None:
    project_dir: Path = _built_project(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("preview", "order_names", "--target", "qa"), project_dir=project_dir
    )

    assert result.returncode != 0
    assert "rows" not in result.stdout
    assert "C330" in result.stderr
    assert "customers, orders" in result.stderr
    assert "--defer-to" in result.stderr


def test_given_rows_past_the_limit_raise_when_previewing_then_the_warehouse_never_reads_them(
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders_preview",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/models/guarded_orders.sql": (
                "MODEL (description 'Synthetic rows.', materialized view);\n\n"
                "SELECT CASE WHEN range < 100000 THEN range "
                "ELSE error('read past the preview limit') END AS order_id FROM range(1000000)\n"
            ),
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("preview", "guarded_orders", "--limit", "1000", "--json"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    document: dict[str, object] = json.loads(result.stdout)
    assert len(document["rows"]) == 1000
    assert str(document["sql"]).rstrip().endswith("LIMIT 1000")
