from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import (
    BigQueryRenderRelationCommentsTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryRenderRelationCommentsTestCase(
            description="a created view sets its description, then every described column in one alter",
            comments=RelationComments(
                is_view=True,
                table="Bob's orders",
                columns=(("OrderId", "The order."), ("amount", "In cents."), ("note", None)),
                clears=False,
            ),
            expected_statements=(
                "ALTER VIEW `p.raw.orders` SET OPTIONS (description = 'Bob\\'s orders')",
                "ALTER VIEW `p.raw.orders` ALTER COLUMN `OrderId` SET OPTIONS"
                " (description = 'The order.'), ALTER COLUMN `amount` SET OPTIONS"
                " (description = 'In cents.')",
            ),
        ),
        BigQueryRenderRelationCommentsTestCase(
            description="a kept table sets NULL on what lost its description",
            comments=RelationComments(
                is_view=False,
                table=None,
                columns=(("id", None),),
                clears=True,
            ),
            expected_statements=(
                "ALTER TABLE `p.raw.orders` SET OPTIONS (description = NULL)",
                "ALTER TABLE `p.raw.orders` ALTER COLUMN `id` SET OPTIONS (description = NULL)",
            ),
        ),
        BigQueryRenderRelationCommentsTestCase(
            description="a created relation with nothing described sends nothing",
            comments=RelationComments(
                is_view=False, table=None, columns=(("id", None),), clears=False
            ),
            expected_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relation_comments_when_rendering_then_bigquery_sends_at_most_two_statements(
    test_case: BigQueryRenderRelationCommentsTestCase,
) -> None:
    statements: tuple[str, ...] = BigQueryAdapter().render_relation_comments(
        destination="`p.raw.orders`", comments=test_case.comments
    )

    assert statements == test_case.expected_statements
