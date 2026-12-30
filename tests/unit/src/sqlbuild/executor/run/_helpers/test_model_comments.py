"""Tests for the column comments a built model writes."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledRelationLocation,
    CompiledResourceType,
    MaterializationType,
    ModelPlanEntry,
    PlanAction,
    PlanReason,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.executor.run._helpers.materializations import comments as comments_module
from sqlbuild.executor.run._helpers.materializations.comments import write_model_comments
from sqlbuild.executor.run.models import ModelMaterializationContext
from tests.unit.src.sqlbuild.executor.run._helpers._test_types import (
    PartialColumnsCommentsTestCase,
    SnowflakeColumnCommentsTestCase,
)
from tests.unit.src.sqlbuild.executor.run._helpers.helpers import (
    RecordingConnection,
    RecordingSnowflakeAdapter,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeColumnCommentsTestCase(
            description="a created table comments a quoted mixed-case column by its exact name",
            column_comments=(("ID", "Id."), ("OrderId", "The order.")),
            compiled_columns=("id", "OrderId"),
            listed_columns=("id", '"OrderId"'),
            comments_changed=False,
            expected_statements=(
                "ALTER TABLE DB.RAW.ORDERS ALTER COLUMN \"ID\" COMMENT 'Id.',"
                " COLUMN \"OrderId\" COMMENT 'The order.'",
            ),
        ),
        SnowflakeColumnCommentsTestCase(
            description="changed comments reach a quoted column the warehouse lists",
            column_comments=(("OrderId", "The order."),),
            compiled_columns=("id", "OrderId"),
            listed_columns=("id", '"OrderId"'),
            comments_changed=True,
            expected_statements=(
                "ALTER TABLE DB.RAW.ORDERS UNSET COMMENT",
                'ALTER TABLE DB.RAW.ORDERS ALTER COLUMN "ID" UNSET COMMENT,'
                " COLUMN \"OrderId\" COMMENT 'The order.'",
            ),
        ),
        SnowflakeColumnCommentsTestCase(
            description="a quoted column takes no description of another spelling",
            column_comments=(("ORDERID", "Folded order."),),
            compiled_columns=("OrderId",),
            listed_columns=('"OrderId"',),
            comments_changed=False,
            expected_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_columns_when_writing_model_comments_then_quoted_names_are_matched_exactly(
    test_case: SnowflakeColumnCommentsTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(
        comments_module,
        "cached_relation_columns",
        lambda **_: tuple(ColumnInfo(name=name, type="TEXT") for name in test_case.listed_columns),
    )
    entry: ModelPlanEntry = ModelPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name="orders"),
        name="orders",
        relative_path=Path("sql/models/orders.sql"),
        materialization_type=MaterializationType.TABLE,
        action=PlanAction.CREATE_TABLE,
        reason=PlanReason.FIRST_RUN,
        destination=CompiledRelationLocation(
            database="DB", schema="RAW", name="ORDERS", qualified_name="DB.RAW.ORDERS"
        ),
        fingerprint_query_sql='SELECT 1 AS id, 2 AS "OrderId"',
        resolved_sql='SELECT 1 AS id, 2 AS "OrderId"',
        logical_ddl='CREATE TABLE DB.RAW.ORDERS AS SELECT 1 AS id, 2 AS "OrderId"',
        expected_output_columns=test_case.compiled_columns,
        column_comments=test_case.column_comments,
        comments_changed=test_case.comments_changed,
    )
    recorder: StatementRecorder = StatementRecorder()

    write_model_comments(
        context=ModelMaterializationContext(
            entry=entry,
            adapter=RecordingSnowflakeAdapter(),
            connection=RecordingConnection(),
            model_locations={},
            seed_locations={},
            source_map={},
            python_source_read_map={},
            model_audits=(),
            run_id="test_run",
            query_change_tracking=True,
        ),
        name="ORDERS",
        is_view=False,
        created=True,
        statement_recorder=recorder,
    )

    assert tuple(event.content for event in recorder.events) == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        PartialColumnsCommentsTestCase(
            description="compile's columns cover every described column, so the table is not read",
            column_comments=(("id", "Order id."), ("amount", "Amount.")),
            compiled_columns=("id", "amount"),
            listed_columns=("id", "amount"),
            expected_catalog_reads=0,
            expected_statements=(
                "COMMENT ON COLUMN main.orders.\"id\" IS 'Order id.'",
                "COMMENT ON COLUMN main.orders.\"amount\" IS 'Amount.'",
            ),
        ),
        PartialColumnsCommentsTestCase(
            description="a described column compile does not list makes the table's columns read",
            column_comments=(("id", "Order id."), ("amount", "Amount.")),
            compiled_columns=("id",),
            listed_columns=("id", "amount"),
            expected_catalog_reads=1,
            expected_statements=(
                "COMMENT ON COLUMN main.orders.\"id\" IS 'Order id.'",
                "COMMENT ON COLUMN main.orders.\"amount\" IS 'Amount.'",
            ),
        ),
        PartialColumnsCommentsTestCase(
            description="a quoted compiled column matches only its exact spelling",
            column_comments=(("id", "Order id."), ("amount", "Amount.")),
            compiled_columns=("id", '"Amount"'),
            listed_columns=("id", "Amount"),
            expected_catalog_reads=1,
            expected_statements=(
                "COMMENT ON COLUMN main.orders.\"id\" IS 'Order id.'",
                "COMMENT ON COLUMN main.orders.\"Amount\" IS 'Amount.'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_compiled_columns_when_writing_duckdb_comments_then_the_table_is_read_only_when_they_miss_one(
    test_case: PartialColumnsCommentsTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    reads: list[str] = []

    def listed(**read: object) -> tuple[ColumnInfo, ...]:
        reads.append(str(read["name"]))
        return tuple(ColumnInfo(name=name, type="INTEGER") for name in test_case.listed_columns)

    monkeypatch.setattr(comments_module, "cached_relation_columns", listed)
    entry: ModelPlanEntry = ModelPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name="orders"),
        name="orders",
        relative_path=Path("sql/models/orders.sql"),
        materialization_type=MaterializationType.TABLE,
        action=PlanAction.CREATE_TABLE,
        reason=PlanReason.FIRST_RUN,
        destination=CompiledRelationLocation(
            database=None, schema="main", name="orders", qualified_name="main.orders"
        ),
        fingerprint_query_sql="SELECT 1 AS id, 2 AS amount",
        resolved_sql="SELECT 1 AS id, 2 AS amount",
        logical_ddl="CREATE TABLE main.orders AS SELECT 1 AS id, 2 AS amount",
        expected_output_columns=test_case.compiled_columns,
        column_comments=test_case.column_comments,
        comments_changed=False,
    )
    recorder: StatementRecorder = StatementRecorder()

    write_model_comments(
        context=ModelMaterializationContext(
            entry=entry,
            adapter=DuckDbAdapter(),
            connection=RecordingConnection(),
            model_locations={},
            seed_locations={},
            source_map={},
            python_source_read_map={},
            model_audits=(),
            run_id="test_run",
            query_change_tracking=True,
        ),
        name="orders",
        is_view=False,
        created=True,
        statement_recorder=recorder,
    )

    assert len(reads) == test_case.expected_catalog_reads
    assert tuple(event.content for event in recorder.events) == test_case.expected_statements
