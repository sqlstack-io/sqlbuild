from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from tests.unit.src.sqlbuild.adapters.databricks._test_types import (
    DatabricksRenderRelationCommentsTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksRenderRelationCommentsTestCase(
            description="a kept table clears a column with an empty comment, which NULL doesn't",
            comments=RelationComments(
                is_view=False,
                table=None,
                columns=(("id", None), ("amount", "In cents.")),
                clears=True,
            ),
            expected_statements=(
                "COMMENT ON TABLE `w`.`raw`.`orders` IS NULL",
                "COMMENT ON COLUMN `w`.`raw`.`orders`.`id` IS ''",
                "COMMENT ON COLUMN `w`.`raw`.`orders`.`amount` IS 'In cents.'",
            ),
        ),
        DatabricksRenderRelationCommentsTestCase(
            description="a created view leaves its undescribed columns alone",
            comments=RelationComments(
                is_view=True,
                table="Bob's orders",
                columns=(("id", None), ("amount", "In cents.")),
                clears=False,
            ),
            expected_statements=(
                "COMMENT ON VIEW `w`.`raw`.`orders` IS 'Bob\\'s orders'",
                "COMMENT ON COLUMN `w`.`raw`.`orders`.`amount` IS 'In cents.'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relation_comments_when_rendering_then_databricks_clears_columns_with_empty_text(
    test_case: DatabricksRenderRelationCommentsTestCase,
) -> None:
    statements: tuple[str, ...] = DatabricksAdapter().render_relation_comments(
        destination="`w`.`raw`.`orders`", comments=test_case.comments
    )

    assert statements == test_case.expected_statements
