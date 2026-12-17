from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from tests.unit.src.sqlbuild.adapters.databricks._test_types import (
    DatabricksRebuildLossesTestCase,
    DatabricksTypeWideningTestCase,
)
from tests.unit.src.sqlbuild.adapters.databricks.helpers import (
    FakeDatabricksMetadataConnection,
    FakeDatabricksMetadataCursor,
)
from tests.unit.src.sqlbuild.adapters.helpers import FetchedRows

_SQL: str = "SHOW TBLPROPERTIES main.mart.orders ('delta.enableTypeWidening')"


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksTypeWideningTestCase(
            description="a table that enables type widening widens in place",
            property_rows=(("delta.enableTypeWidening", "true"),),
            expected_in_place=True,
            expected_sql=_SQL,
        ),
        DatabricksTypeWideningTestCase(
            description="a table without the property is rebuilt, never given it",
            property_rows=(
                (
                    "delta.enableTypeWidening",
                    "Table main.mart.orders does not have property: delta.enableTypeWidening",
                ),
            ),
            expected_in_place=False,
            expected_sql=_SQL,
        ),
        DatabricksTypeWideningTestCase(
            description="a table that turned type widening off is rebuilt",
            property_rows=(("delta.enableTypeWidening", "false"),),
            expected_in_place=False,
            expected_sql=_SQL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_delta_table_when_widening_a_decimal_then_the_property_decides_in_place(
    test_case: DatabricksTypeWideningTestCase,
) -> None:
    cursor: FakeDatabricksMetadataCursor = FakeDatabricksMetadataCursor(
        rows=list(test_case.property_rows)
    )

    in_place: bool = DatabricksAdapter().alters_column_types_in_place(
        connection=FakeDatabricksMetadataConnection((cursor,)),
        destination="main.mart.orders",
        changes=(
            (ColumnInfo(name="amount", type="DECIMAL(2,1)"), ColumnInfo("amount", "DECIMAL(4,2)")),
        ),
    )

    assert (in_place, cursor.executed_sql, cursor.closed) == (
        test_case.expected_in_place,
        test_case.expected_sql,
        True,
    )


_MASK_SQL: str = (
    "SELECT column_name, mask_name FROM `main`.information_schema.column_masks "
    "WHERE table_schema = 'mart' AND table_name = 'orders'"
)
_MANAGED: list[tuple[str, str]] = [
    ("delta.minWriterVersion", "7"),
    ("delta.rowTracking.materializedRowIdColumnName", "_row-id-col-1"),
    ("io.unitycatalog.tableId", "table-1"),
    ("clusteringColumns", "[]"),
]


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksRebuildLossesTestCase(
            description="masks, a row filter and undeclared properties are each named",
            live="`main`.`mart`.`Orders`",
            masks=[("email", "main.gov.mask_email")],
            filters=[("main.gov.region_filter", "")],
            live_properties=[
                ("delta.enableChangeDataFeed", "true"),
                ("team.owner", "sales"),
                *_MANAGED,
            ],
            rebuilt_properties=[("delta.enableChangeDataFeed", "false")],
            expected_losses=(
                "column mask main.gov.mask_email on column email",
                "row filter main.gov.region_filter",
                "table property 'delta.enableChangeDataFeed' = 'true'",
                "table property 'team.owner' = 'sales'",
            ),
            expected_mask_sql=_MASK_SQL,
        ),
        DatabricksRebuildLossesTestCase(
            description=(
                "properties the model declares and ones Delta manages for each table lose nothing"
            ),
            live="`main`.`mart`.`orders`",
            masks=[],
            filters=[],
            live_properties=[("team.owner", "sales"), *_MANAGED],
            rebuilt_properties=[
                ("team.owner", "sales"),
                ("delta.minWriterVersion", "7"),
                ("delta.rowTracking.materializedRowIdColumnName", "_row-id-col-2"),
                ("io.unitycatalog.tableId", "table-2"),
            ],
            expected_losses=(),
            expected_mask_sql=_MASK_SQL,
        ),
        DatabricksRebuildLossesTestCase(
            description="storage settings a user chose are named when the copy differs",
            live="`main`.`mart`.`orders`",
            masks=[],
            filters=[],
            live_properties=[
                ("delta.parquet.compression.codec", "gzip"),
                ("delta.checkpointRetentionDuration", "interval 7 days"),
                ("delta.enableRowTracking", "false"),
                ("delta.checkpoint.writeStatsAsStruct", "true"),
            ],
            rebuilt_properties=[
                ("delta.parquet.compression.codec", "zstd"),
                ("delta.enableRowTracking", "true"),
                ("delta.checkpoint.writeStatsAsStruct", "true"),
            ],
            expected_losses=(
                "table property 'delta.checkpointRetentionDuration' = 'interval 7 days'",
                "table property 'delta.enableRowTracking' = 'false'",
                "table property 'delta.parquet.compression.codec' = 'gzip'",
            ),
            expected_mask_sql=_MASK_SQL,
        ),
        DatabricksRebuildLossesTestCase(
            description="a two-part name reads the current catalog",
            live="`mart`.`orders`",
            masks=[],
            filters=[],
            live_properties=[],
            rebuilt_properties=[],
            expected_losses=(),
            expected_mask_sql=_MASK_SQL.replace("`main`.", ""),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_live_delta_table_when_widening_rebuilds_it_then_names_what_the_clone_would_drop(
    monkeypatch: pytest.MonkeyPatch, test_case: DatabricksRebuildLossesTestCase
) -> None:
    rebuilt: str = "`main`.`mart`.`orders__sqb_staging`"
    rows: dict[str, list[tuple[str, str]]] = {
        "SELECT column_name": test_case.masks,
        "SELECT filter_name": test_case.filters,
        f"SHOW TBLPROPERTIES {test_case.live}": test_case.live_properties,
        f"SHOW TBLPROPERTIES {rebuilt}": test_case.rebuilt_properties,
    }
    executed: list[str] = []

    def execute(*, connection: object, sql: str) -> FetchedRows:
        del connection
        executed.append(sql)
        return FetchedRows(next(found for start, found in rows.items() if sql.startswith(start)))

    adapter: DatabricksAdapter = DatabricksAdapter()
    monkeypatch.setattr(adapter, "execute", execute)

    losses: tuple[str, ...] = (
        *adapter.table_rebuild_losses(connection=object(), live=test_case.live),
        *adapter.widened_rebuild_losses(connection=object(), live=test_case.live, rebuilt=rebuilt),
    )

    assert (losses, executed[0]) == (test_case.expected_losses, test_case.expected_mask_sql)
