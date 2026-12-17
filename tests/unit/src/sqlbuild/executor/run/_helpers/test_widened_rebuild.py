"""Tests for widening a stored decimal: wide columns kept, and the copy a failed rebuild leaves."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledRelationLocation,
    CompiledResourceType,
    MaterializationType,
    ModelPlanEntry,
    OnSchemaChange,
    PlanAction,
    PlanReason,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.materializations import incremental as incremental_module
from sqlbuild.executor.run._helpers.materializations.incremental import (
    _apply_schema_change,
    _split_decimal_widenings,
)
from sqlbuild.executor.run.models import ModelMaterializationContext
from tests.unit.src.sqlbuild.executor.run._helpers._test_types import (
    DecimalWideningSplitTestCase,
    WidenedRebuildFailureTestCase,
    WidenedRebuildLossTestCase,
)


class _RebuildingDuckDbAdapter(DuckDbAdapter):
    """DuckDB told it cannot alter a column type in place, so a widening rebuilds the table."""

    def alters_column_types_in_place(self, **_: Any) -> bool:
        return False


class _PromotionFailedError(Exception):
    """The promotion of the rebuilt copy failed."""


@pytest.mark.parametrize(
    "test_case",
    [
        WidenedRebuildFailureTestCase(
            description="a live table that survives the failure keeps no copy beside it",
            promotion_sql="SELECT 1",
            expected_tables=("arrivals",),
        ),
        WidenedRebuildFailureTestCase(
            description="the copy is kept when the failed promotion left no live table",
            promotion_sql="DROP TABLE main.arrivals",
            expected_tables=("arrivals__staging",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failed_promotion_when_rebuilding_a_widened_table_then_copy_is_dropped_only_beside_live(
    test_case: WidenedRebuildFailureTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: _RebuildingDuckDbAdapter = _RebuildingDuckDbAdapter()
    connection: Any = adapter.connect({"database": ":memory:"})
    connection.execute("CREATE TABLE main.arrivals AS SELECT CAST(1.5 AS DECIMAL(2,1)) AS amount")

    def failing_promotion(**_: Any) -> None:
        connection.execute(test_case.promotion_sql)
        raise _PromotionFailedError

    monkeypatch.setattr(incremental_module, "promote_relation_to_destination", failing_promotion)
    entry: ModelPlanEntry = ModelPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name="arrivals"),
        name="arrivals",
        relative_path=Path("sql/models/arrivals.sql"),
        materialization_type=MaterializationType.INCREMENTAL,
        action=PlanAction.INCREMENTAL_APPEND,
        reason=PlanReason.NORMAL_INCREMENTAL,
        destination=CompiledRelationLocation(
            database=None, schema="main", name="arrivals", qualified_name="main.arrivals"
        ),
        fingerprint_query_sql="SELECT 12.25 AS amount",
        resolved_sql="SELECT 12.25 AS amount",
        logical_ddl="",
    )

    with pytest.raises(_PromotionFailedError):
        _ = _apply_schema_change(
            context=ModelMaterializationContext(
                entry=entry,
                adapter=adapter,
                connection=connection,
                model_locations={},
                seed_locations={},
                source_map={},
                python_source_read_map={},
                model_audits=(),
                run_id="test_run",
                query_change_tracking=False,
            ),
            adapter=adapter,
            connection=connection,
            target_qualified="main.arrivals",
            target_columns=(ColumnInfo(name="amount", type="DECIMAL(2,1)"),),
            delta_columns=(ColumnInfo(name="amount", type="DECIMAL(4,2)"),),
            on_schema_change=OnSchemaChange.APPEND_NEW_COLUMNS,
            statement_recorder=StatementRecorder(),
            declared_columns=(),
        )

    assert (
        tuple(
            row[0]
            for row in connection.execute(
                "SELECT table_name FROM information_schema.tables ORDER BY 1"
            ).fetchall()
        )
        == test_case.expected_tables
    )


class _PolicyGuardedDuckDbAdapter(_RebuildingDuckDbAdapter):
    """A rebuilding DuckDB whose live table carries what the rebuild would drop."""

    def __init__(self, test_case: WidenedRebuildLossTestCase) -> None:
        super().__init__()
        self.test_case: WidenedRebuildLossTestCase = test_case

    def table_rebuild_losses(self, **_: Any) -> tuple[str, ...]:
        return self.test_case.live_losses

    def widened_rebuild_losses(self, **_: Any) -> tuple[str, ...]:
        return self.test_case.compared_losses


@pytest.mark.parametrize(
    "test_case",
    [
        WidenedRebuildLossTestCase(
            description="a loss the live table shows is refused before any copy is made",
            live_losses=("masking policy GUARD on column amount",),
            compared_losses=(),
            expected_copies=0,
        ),
        WidenedRebuildLossTestCase(
            description="a loss only the copy shows is refused and the copy dropped",
            live_losses=(),
            compared_losses=("masking policy GUARD on column amount",),
            expected_copies=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rebuild_that_would_drop_a_policy_when_widening_then_it_is_refused_and_copy_dropped(
    test_case: WidenedRebuildLossTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: _PolicyGuardedDuckDbAdapter = _PolicyGuardedDuckDbAdapter(test_case)
    connection: Any = adapter.connect({"database": ":memory:"})
    connection.execute("CREATE TABLE main.arrivals AS SELECT CAST(1.5 AS DECIMAL(2,1)) AS amount")
    promoted: list[object] = []
    copies: list[object] = []
    monkeypatch.setattr(
        incremental_module,
        "promote_relation_to_destination",
        lambda **kwargs: promoted.append(kwargs),
    )
    create_copy: Callable[..., object] = incremental_module.create_intermediate_table

    def counted_copy(**kwargs: Any) -> object:
        copies.append(kwargs["destination"])
        return create_copy(**kwargs)

    monkeypatch.setattr(incremental_module, "create_intermediate_table", counted_copy)
    entry: ModelPlanEntry = ModelPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name="arrivals"),
        name="arrivals",
        relative_path=Path("sql/models/arrivals.sql"),
        materialization_type=MaterializationType.INCREMENTAL,
        action=PlanAction.INCREMENTAL_APPEND,
        reason=PlanReason.NORMAL_INCREMENTAL,
        destination=CompiledRelationLocation(
            database=None, schema="main", name="arrivals", qualified_name="main.arrivals"
        ),
        fingerprint_query_sql="SELECT 12.25 AS amount",
        resolved_sql="SELECT 12.25 AS amount",
        logical_ddl="",
    )

    with pytest.raises(ExecutorInputError) as raised:
        _ = _apply_schema_change(
            context=ModelMaterializationContext(
                entry=entry,
                adapter=adapter,
                connection=connection,
                model_locations={},
                seed_locations={},
                source_map={},
                python_source_read_map={},
                model_audits=(),
                run_id="test_run",
                query_change_tracking=False,
            ),
            adapter=adapter,
            connection=connection,
            target_qualified="main.arrivals",
            target_columns=(ColumnInfo(name="amount", type="DECIMAL(2,1)"),),
            delta_columns=(ColumnInfo(name="amount", type="DECIMAL(4,2)"),),
            on_schema_change=OnSchemaChange.APPEND_NEW_COLUMNS,
            statement_recorder=StatementRecorder(),
            declared_columns=(),
        )

    assert "the rebuild would drop masking policy GUARD on column amount" in str(raised.value)
    assert "sqb build --full-refresh --select arrivals" in str(raised.value.help)
    assert (promoted, len(copies)) == ([], test_case.expected_copies)
    assert connection.execute(
        "SELECT table_name, data_type FROM information_schema.columns ORDER BY 1"
    ).fetchall() == [("arrivals", "DECIMAL(2,1)")]


@pytest.mark.parametrize(
    "test_case",
    [
        DecimalWideningSplitTestCase(
            description="a 50-digit column holding an 18-digit decimal is kept",
            stored_type="Decimal(50, 2)",
            incoming_type="Decimal(18, 2)",
            expected_widened_types=(),
        ),
        DecimalWideningSplitTestCase(
            description="a 76-digit column holding a 38-digit decimal is kept",
            stored_type="Decimal(76, 10)",
            incoming_type="Decimal(38, 10)",
            expected_widened_types=(),
        ),
        DecimalWideningSplitTestCase(
            description="a 10-digit column widens to hold more decimal places",
            stored_type="Decimal(10, 2)",
            incoming_type="Decimal(9, 4)",
            expected_widened_types=("DECIMAL(12,4)",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_stored_decimal_when_splitting_type_changes_then_only_columns_needing_room_widen(
    test_case: DecimalWideningSplitTestCase,
) -> None:
    remaining: list[ColumnInfo]
    widened: list[ColumnInfo]
    remaining, widened = _split_decimal_widenings(
        adapter=ClickHouseAdapter(),
        target_map={"amount": test_case.stored_type},
        type_changed=[ColumnInfo(name="amount", type=test_case.incoming_type)],
        declared_names=frozenset(),
        model_name="arrivals",
    )

    assert (remaining, tuple(column.type for column in widened)) == (
        [],
        test_case.expected_widened_types,
    )
