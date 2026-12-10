from __future__ import annotations

from operator import itemgetter

import pytest

from sqlbuild.adapter.contract.models import DeclaredTableKeys, ForeignKeyConstraint
from sqlbuild.adapters.bigquery._helpers.declared_keys import declared_key_actions
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import DeclaredKeyActionsTestCase

_CUSTOMERS: str = "`shop.sales.customers`"
# Names are part of the warehouse state: a change would drop and re-add every foreign key.
_CUSTOMER_FK: str = "sqb_fk_e7ccdff5a514ffe5"
_REGION_FK: str = "sqb_fk_2510a6d417d52785"


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredKeyActionsTestCase(
            description="a new table gets its primary key before the foreign keys",
            primary=("order_id", "line_number"),
            foreign=(
                ForeignKeyConstraint(
                    columns=("customer_id",), relation=_CUSTOMERS, fields=("customer_id",)
                ),
                ForeignKeyConstraint(
                    columns=("region", "customer_id"),
                    relation=_CUSTOMERS,
                    fields=("region", "customer_id"),
                ),
            ),
            live_primary=(),
            live_foreign=frozenset(),
            expected_actions=(
                "ADD PRIMARY KEY (`order_id`, `line_number`) NOT ENFORCED",
                f"ADD CONSTRAINT {_CUSTOMER_FK} FOREIGN KEY (`customer_id`) "
                f"REFERENCES {_CUSTOMERS}(`customer_id`) NOT ENFORCED",
                f"ADD CONSTRAINT {_REGION_FK} FOREIGN KEY "
                f"(`region`, `customer_id`) REFERENCES {_CUSTOMERS}(`region`, `customer_id`) "
                "NOT ENFORCED",
            ),
        ),
        DeclaredKeyActionsTestCase(
            description="live keys that match apart from case change nothing",
            primary=("order_id",),
            foreign=(
                ForeignKeyConstraint(
                    columns=("customer_id",), relation=_CUSTOMERS, fields=("customer_id",)
                ),
            ),
            live_primary=("ORDER_ID",),
            live_foreign=frozenset({_CUSTOMER_FK}),
            expected_actions=(),
        ),
        DeclaredKeyActionsTestCase(
            description="a reordered primary key is dropped and added again",
            primary=("line_number", "order_id"),
            foreign=(),
            live_primary=("order_id", "line_number"),
            live_foreign=frozenset(),
            expected_actions=(
                "DROP PRIMARY KEY IF EXISTS",
                "ADD PRIMARY KEY (`line_number`, `order_id`) NOT ENFORCED",
            ),
        ),
        DeclaredKeyActionsTestCase(
            description="removed keys are dropped, but a foreign key a person added stays",
            primary=(),
            foreign=(),
            live_primary=("order_id",),
            live_foreign=frozenset({_CUSTOMER_FK, "orders_customer_fk"}),
            expected_actions=(
                f"DROP CONSTRAINT IF EXISTS {_CUSTOMER_FK}",
                "DROP PRIMARY KEY IF EXISTS",
            ),
        ),
        DeclaredKeyActionsTestCase(
            description="a foreign key whose target changed replaces the old one",
            primary=("order_id",),
            foreign=(
                ForeignKeyConstraint(
                    columns=("customer_id",),
                    relation="`shop.sales.accounts`",
                    fields=("customer_id",),
                ),
            ),
            live_primary=("order_id",),
            live_foreign=frozenset({_CUSTOMER_FK}),
            expected_actions=(
                f"DROP CONSTRAINT IF EXISTS {_CUSTOMER_FK}",
                "ADD CONSTRAINT sqb_fk_bc606b4d03f080e6 FOREIGN KEY (`customer_id`) "
                "REFERENCES `shop.sales.accounts`(`customer_id`) NOT ENFORCED",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_and_live_keys_when_diffing_then_bigquery_alters_only_the_difference(
    test_case: DeclaredKeyActionsTestCase,
) -> None:
    actions: tuple[str, ...] = tuple(
        map(
            itemgetter(1),
            declared_key_actions(
                keys=DeclaredTableKeys(
                    primary=test_case.primary, foreign=test_case.foreign, rely=False
                ),
                live_primary=test_case.live_primary,
                live_foreign=test_case.live_foreign,
            ),
        )
    )

    assert actions == test_case.expected_actions
