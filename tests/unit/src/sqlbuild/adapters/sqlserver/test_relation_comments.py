from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters.sqlserver._test_types import (
    SqlServerRenderRelationCommentsTestCase,
)

_TABLE_LEVELS: str = (
    "@level0type = N'SCHEMA', @level0name = N'dbo', @level1type = N'TABLE', @level1name = N'orders'"
)
_TABLE_EXISTS: str = (
    "IF EXISTS (SELECT 1 FROM db.sys.extended_properties WHERE class = 1 "
    "AND major_id = OBJECT_ID(N'db.dbo.orders') AND minor_id = 0 AND name = N'MS_Description')"
)
_ID_EXISTS: str = (
    "IF EXISTS (SELECT 1 FROM db.sys.extended_properties WHERE class = 1 "
    "AND major_id = OBJECT_ID(N'db.dbo.orders') AND minor_id = (SELECT column_id "
    "FROM db.sys.columns WHERE object_id = OBJECT_ID(N'db.dbo.orders') AND name = N'Id') "
    "AND name = N'MS_Description')"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerRenderRelationCommentsTestCase(
            description="a created table adds or updates its description, escaping quotes",
            destination="db.dbo.orders",
            comments=RelationComments(
                is_view=False, table="Bob's orders", columns=(("Id", None),), clears=False
            ),
            expected_statements=(
                f"{_TABLE_EXISTS} EXEC db.sys.sp_updateextendedproperty "
                f"@name = N'MS_Description', @value = N'Bob''s orders', {_TABLE_LEVELS} "
                "ELSE EXEC db.sys.sp_addextendedproperty "
                f"@name = N'MS_Description', @value = N'Bob''s orders', {_TABLE_LEVELS}",
            ),
        ),
        SqlServerRenderRelationCommentsTestCase(
            description="a kept table drops what lost its description",
            destination="db.dbo.orders",
            comments=RelationComments(
                is_view=False, table=None, columns=(("Id", None),), clears=True
            ),
            expected_statements=(
                f"{_TABLE_EXISTS} EXEC db.sys.sp_dropextendedproperty "
                f"@name = N'MS_Description', {_TABLE_LEVELS}",
                f"{_ID_EXISTS} EXEC db.sys.sp_dropextendedproperty "
                f"@name = N'MS_Description', {_TABLE_LEVELS}, "
                "@level2type = N'COLUMN', @level2name = N'Id'",
            ),
        ),
        SqlServerRenderRelationCommentsTestCase(
            description="a bracketed reserved-word view names its parts without the brackets",
            destination="[db].dbo.[order]",
            comments=RelationComments(is_view=True, table="v", columns=(), clears=False),
            expected_statements=(
                "IF EXISTS (SELECT 1 FROM [db].sys.extended_properties WHERE class = 1 "
                "AND major_id = OBJECT_ID(N'[db].dbo.[order]') AND minor_id = 0 "
                "AND name = N'MS_Description') EXEC [db].sys.sp_updateextendedproperty "
                "@name = N'MS_Description', @value = N'v', @level0type = N'SCHEMA', "
                "@level0name = N'dbo', @level1type = N'VIEW', @level1name = N'order' "
                "ELSE EXEC [db].sys.sp_addextendedproperty @name = N'MS_Description', "
                "@value = N'v', @level0type = N'SCHEMA', @level0name = N'dbo', "
                "@level1type = N'VIEW', @level1name = N'order'",
            ),
        ),
        SqlServerRenderRelationCommentsTestCase(
            description="a view without a schema names the session's default schema",
            destination="orders",
            comments=RelationComments(is_view=True, table="v", columns=(), clears=False),
            expected_statements=(
                "DECLARE @schema sysname = SCHEMA_NAME(); "
                "IF EXISTS (SELECT 1 FROM sys.extended_properties WHERE class = 1 "
                "AND major_id = OBJECT_ID(N'orders') AND minor_id = 0 "
                "AND name = N'MS_Description') EXEC sys.sp_updateextendedproperty "
                "@name = N'MS_Description', @value = N'v', @level0type = N'SCHEMA', "
                "@level0name = @schema, @level1type = N'VIEW', @level1name = N'orders' "
                "ELSE EXEC sys.sp_addextendedproperty @name = N'MS_Description', "
                "@value = N'v', @level0type = N'SCHEMA', @level0name = @schema, "
                "@level1type = N'VIEW', @level1name = N'orders'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relation_comments_when_rendering_then_sqlserver_writes_extended_properties(
    test_case: SqlServerRenderRelationCommentsTestCase,
) -> None:
    statements: tuple[str, ...] = SqlServerAdapter().render_relation_comments(
        destination=test_case.destination, comments=test_case.comments
    )

    assert statements == test_case.expected_statements
