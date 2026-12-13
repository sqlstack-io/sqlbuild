"""Real-warehouse e2e: a MotherDuck build writes descriptions as comments and follows an edit."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    build_succeeds,
    commented_incremental_sql,
    comments_project,
)
from tests.e2e.src.sqlbuild.cli.commands.main.motherduck._test_types import (
    MotherDuckWarehouseCommentsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.motherduck.helpers import (
    build_motherduck_project_toml,
    cleanup_motherduck_schema,
    motherduck_relation_comments,
)
from tests.integration.src.sqlbuild.adapters.motherduck.helpers import build_unique_schema_name


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckWarehouseCommentsE2ETestCase(
            description="a seed, view, table and kept incremental, then edits that rebuild a table and drop a column comment",
            edited_description="Orders, appended.",
            expected_created={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders as a table.",
                "orders_incremental": "Orders kept incrementally.",
                "orders_incremental.id": "Incremental id.",
                "orders_incremental.amount": "Amount in cents.",
            },
            expected_edited={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders, rebuilt.",
                "orders_incremental": "Orders, appended.",
                "orders_incremental.amount": "Amount in cents.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_motherduck_models_when_descriptions_change_then_comments_follow(
    test_case: MotherDuckWarehouseCommentsE2ETestCase, tmp_path: Path
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_comments")
    project_dir: Path = comments_project(
        tmp_path,
        "",
        build_motherduck_project_toml(project_name="comments_project", schema_name=schema_name),
    )
    try:
        build_succeeds(project_dir)
        created: dict[str, object] = motherduck_relation_comments(schema_name)
        (project_dir / "sql/models/orders_incremental.sql").write_text(
            commented_incremental_sql(test_case.edited_description, "")
        )
        (project_dir / "sql/models/orders_table.sql").write_text(
            'MODEL (description "Orders, rebuilt.", materialized table);\n\n'
            'SELECT id, amount FROM __seed("orders_raw")\n'
        )
        build_succeeds(project_dir)

        assert created == test_case.expected_created
        assert motherduck_relation_comments(schema_name) == test_case.expected_edited
    finally:
        cleanup_motherduck_schema(schema_name=schema_name)
