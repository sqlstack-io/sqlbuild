"""E2E tests for the table and column comments a Postgres build writes from descriptions."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import build_succeeds
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresWarehouseCommentsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    commented_postgres_incremental_sql,
    commented_postgres_view_sql,
    ensure_postgres_schema_ready,
    execute_postgres_sql,
    postgres_relation_comments,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresWarehouseCommentsE2ETestCase(
            description="folded column names, quotes, and an edit on a kept incremental",
            edited_description="Orders, appended.",
            expected_created={
                "orders_raw": "Raw orders.",
                "orders_view": "It's a view.",
                "orders_view.id": "View id.",
                "orders": "Orders kept incrementally.",
                "orders.amount": "Amount in cents.",
            },
            expected_edited={
                "orders_raw": "Raw orders.",
                "orders_view": "It's a view.",
                "orders": "Orders, appended.",
                "orders.amount": "Amount in cents.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_postgres_models_when_descriptions_change_then_comments_follow(
    test_case: PostgresWarehouseCommentsE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="comments")
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="comments_project",
        repo_files={
            "sqlbuild_project.toml": build_postgres_project_toml(
                project_name="comments_project",
                schema_name=schema_name,
                config=postgres_e2e_config,
            ),
            "sql/models/orders_view.sql": commented_postgres_view_sql(
                ', columns (id (description "View id."))'
            ),
            "sql/models/orders_raw.sql": (
                'MODEL (description "Raw orders.", materialized table);\n\n'
                "SELECT 1 AS order_id, 10 AS Amount, 'x' AS note\n"
            ),
            "sql/models/orders.sql": commented_postgres_incremental_sql(
                "Orders kept incrementally."
            ),
        },
    )
    try:
        build_succeeds(project_dir)
        created: dict[str, object] = postgres_relation_comments(
            schema_name=schema_name, config=postgres_e2e_config
        )
        execute_postgres_sql(
            sql=f"COMMENT ON COLUMN {schema_name}.orders.note IS 'Set elsewhere.'",
            config=postgres_e2e_config,
        )
        (project_dir / "sql/models/orders_view.sql").write_text(commented_postgres_view_sql(""))
        (project_dir / "sql/models/orders.sql").write_text(
            commented_postgres_incremental_sql(test_case.edited_description)
        )
        build_succeeds(project_dir)
        edited: dict[str, object] = postgres_relation_comments(
            schema_name=schema_name, config=postgres_e2e_config
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)

    assert created == test_case.expected_created
    assert edited == test_case.expected_edited
