from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeRenderRelationCommentsTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderRelationCommentsTestCase(
            description="a created view folds unquoted names and keeps quoted ones, in one alter",
            comments=RelationComments(
                is_view=True,
                table="Bob's orders",
                columns=(('"OrderId"', "The order."), ("amount", "In cents."), ("note", None)),
                clears=False,
            ),
            expected_statements=(
                "COMMENT ON VIEW db.raw.orders IS 'Bob''s orders'",
                "ALTER VIEW db.raw.orders ALTER COLUMN \"OrderId\" COMMENT 'The order.',"
                " COLUMN \"AMOUNT\" COMMENT 'In cents.'",
            ),
        ),
        SnowflakeRenderRelationCommentsTestCase(
            description="a kept table unsets what lost its description, since NULL is refused",
            comments=RelationComments(
                is_view=False,
                table=None,
                columns=(("id", None), ("amount", "In cents.")),
                clears=True,
            ),
            expected_statements=(
                "ALTER TABLE db.raw.orders UNSET COMMENT",
                'ALTER TABLE db.raw.orders ALTER COLUMN "ID" UNSET COMMENT,'
                " COLUMN \"AMOUNT\" COMMENT 'In cents.'",
            ),
        ),
        SnowflakeRenderRelationCommentsTestCase(
            description="a created relation with nothing described sends nothing",
            comments=RelationComments(
                is_view=False, table=None, columns=(("id", None),), clears=False
            ),
            expected_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relation_comments_when_rendering_then_snowflake_sends_at_most_two_statements(
    test_case: SnowflakeRenderRelationCommentsTestCase,
) -> None:
    statements: tuple[str, ...] = SnowflakeAdapter().render_relation_comments(
        destination="db.raw.orders", comments=test_case.comments
    )

    assert statements == test_case.expected_statements
