"""Integration tests for resolve_model_sql executing resolved SQL against real DuckDB."""

from __future__ import annotations

from typing import Any

import pytest

from sqlbuild._native import (
    CompiledRelationLocation,
    CursorType,
    ModelCursorSnapshot,
    PlannerInputError,
    SourceColumnEntry,
    SourceEntry,
    WarehouseSnapshot,
)
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.compiler.compile.types import CompiledModelView
from tests.integration.src.sqlbuild.compiler.planner._helpers.resolve._test_types import (
    ResolveAndExecuteTestCase,
    ResolveBoundedOverrideTestCase,
    ResolveEmptyCursorInputsTestCase,
    ResolveSourceTestCase,
    ResolveWatermarkFailureTestCase,
)
from tests.integration.src.sqlbuild.compiler.planner._helpers.resolve.helpers import (
    _ResolveResult,
    build_empty_input_model,
    build_empty_input_snapshot,
    build_model,
    fact_events_relation,
    raw_events_source_map,
    resolve_and_execute,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveAndExecuteTestCase(
            description="resolves ref to qualified name and returns all rows",
            setup_sql=(
                "CREATE TABLE staging.raw_orders (order_id INTEGER, status VARCHAR)",
                "INSERT INTO staging.raw_orders VALUES (1, 'paid'), (2, 'shipped'), (3, 'cancelled')",
            ),
            query_sql='SELECT order_id, status FROM __ref("raw_orders")',
            model_config={"materialized": "table", "schema": "staging"},
            ref_names=("raw_orders",),
            expected_row_count=3,
            expected_column_types={"order_id": "INTEGER", "status": "VARCHAR"},
        ),
        ResolveAndExecuteTestCase(
            description="resolves multiple refs in a join and returns matched rows",
            setup_sql=(
                "CREATE TABLE staging.orders (order_id INTEGER, customer_id INTEGER)",
                "INSERT INTO staging.orders VALUES (1, 10), (2, 20)",
                "CREATE TABLE staging.customers (customer_id INTEGER, name VARCHAR)",
                "INSERT INTO staging.customers VALUES (10, 'alice'), (20, 'bob'), (30, 'charlie')",
            ),
            query_sql=(
                'SELECT o.order_id, c.name FROM __ref("orders") o '
                'JOIN __ref("customers") c ON o.customer_id = c.customer_id'
            ),
            model_config={"materialized": "table", "schema": "staging"},
            ref_names=("orders", "customers"),
            expected_row_count=2,
            expected_column_types={"order_id": "INTEGER", "name": "VARCHAR"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_refs_when_resolving_and_executing_then_returns_expected_rows(
    test_case: ResolveAndExecuteTestCase,
    connection: Any,
) -> None:
    statement: str
    for statement in test_case.setup_sql:
        connection.execute(statement)

    model: CompiledModelView = build_model(
        name="test_model",
        query_sql=test_case.query_sql,
        config=test_case.model_config,
        ref_names=test_case.ref_names,
    )
    model_locations: dict[str, CompiledRelationLocation] = {
        ref_name: CompiledRelationLocation(
            database=None,
            schema="staging",
            name=ref_name,
            qualified_name=f"staging.{ref_name}",
        )
        for ref_name in test_case.ref_names
    }

    result: _ResolveResult = resolve_and_execute(
        model=model,
        snapshot=WarehouseSnapshot(),
        model_locations=model_locations,
        source_map={},
        source_warehouse_columns={},
        connection=connection,
    )

    assert len(result.rows) == test_case.expected_row_count
    col_name: str
    expected_type: str
    for col_name, expected_type in test_case.expected_column_types.items():
        assert result.column_types[col_name] == expected_type


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveAndExecuteTestCase(
            description="resolves incremental source with cursor filter and returns bounded rows",
            setup_sql=(
                "CREATE TABLE staging.raw_events (event_id INTEGER, event_time TIMESTAMP)",
                "INSERT INTO staging.raw_events VALUES "
                "(1, '2024-01-01'), (2, '2024-01-15'), (3, '2024-02-01'), (4, '2024-03-01')",
                "CREATE TABLE staging.fact_events (event_id INTEGER, event_time TIMESTAMP)",
                "INSERT INTO staging.fact_events VALUES (1, '2024-01-15')",
            ),
            query_sql='SELECT event_id, event_time FROM __source("raw_events")',
            model_config={
                "materialized": "incremental",
                "incremental_strategy": "delete_insert",
                "cursor": "event_time",
                "cursor_inputs": {"raw_events": "event_time"},
                "schema": "staging",
            },
            ref_names=(),
            expected_row_count=3,
            expected_column_types={"event_id": "INTEGER", "event_time": "TIMESTAMP"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_source_when_resolving_and_executing_then_returns_cursor_bounded_rows(
    test_case: ResolveAndExecuteTestCase,
    connection: Any,
) -> None:
    statement: str
    for statement in test_case.setup_sql:
        connection.execute(statement)

    model: CompiledModelView = build_model(
        name="fact_events",
        query_sql=test_case.query_sql,
        config=test_case.model_config,
        ref_names=test_case.ref_names,
    )
    snapshot: WarehouseSnapshot = WarehouseSnapshot(
        cursor_snapshots={
            "fact_events": ModelCursorSnapshot(
                target_max="2024-01-15 00:00:00",
                upstream_mins=("2024-01-01 00:00:00",),
                upstream_maxes=("2024-03-01 00:00:00",),
            ),
        },
    )

    result: _ResolveResult = resolve_and_execute(
        model=model,
        snapshot=snapshot,
        model_locations={},
        source_map={
            "raw_events": SourceEntry(name="raw_events", schema="staging", table="raw_events")
        },
        source_warehouse_columns={},
        connection=connection,
    )

    assert len(result.rows) == test_case.expected_row_count
    assert "WHERE" in result.resolved_sql
    col_name: str
    expected_type: str
    for col_name, expected_type in test_case.expected_column_types.items():
        assert result.column_types[col_name] == expected_type


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveBoundedOverrideTestCase(
            description="timestamp overrides filter source and resolve intrinsics without snapshot",
            cursor_type=CursorType.TIMESTAMP,
            cursor_grain="hour",
            warehouse_type="TIMESTAMP",
            inserted_values=(
                "('2024-01-01 00:00:00'), ('2024-01-01 01:00:00'), "
                "('2024-01-01 02:00:00'), ('2024-01-01 03:00:00')"
            ),
            start_override="2024-01-01T01:00:00",
            end_override="2024-01-01T03:00:00",
            expected_start_sql="TIMESTAMP '2024-01-01T01:00:00'",
            expected_end_sql="TIMESTAMP '2024-01-01T03:00:00'",
            expected_row_count=2,
        ),
        ResolveBoundedOverrideTestCase(
            description="integer overrides filter source and resolve intrinsics without snapshot",
            cursor_type=CursorType.INTEGER,
            cursor_grain=None,
            warehouse_type="INTEGER",
            inserted_values="(5), (10), (20), (21)",
            start_override="10",
            end_override="20",
            expected_start_sql="10",
            expected_end_sql="21",
            expected_row_count=2,
        ),
        ResolveBoundedOverrideTestCase(
            description="bounded overrides supersede explicitly unavailable watermark tags",
            cursor_type=CursorType.INTEGER,
            cursor_grain=None,
            warehouse_type="INTEGER",
            inserted_values="(5), (10), (20), (21)",
            start_override="10",
            end_override="20",
            expected_start_sql="10",
            expected_end_sql="21",
            expected_row_count=2,
            snapshot_unavailable=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_fully_bounded_overrides_when_snapshot_missing_then_sql_uses_exact_interval(
    test_case: ResolveBoundedOverrideTestCase,
    connection: Any,
) -> None:
    connection.execute(
        f"CREATE TABLE staging.raw_events (event_id INTEGER, cursor_value "
        f"{test_case.warehouse_type})"
    )
    connection.execute(
        "INSERT INTO staging.raw_events "
        f"SELECT row_number() OVER (), value FROM (VALUES {test_case.inserted_values}) AS v(value)"
    )
    model: CompiledModelView = build_model(
        name="fact_events",
        query_sql=(
            "SELECT event_id, cursor_value, __cursor_start() AS range_start, "
            '__cursor_end() AS range_end FROM __source("raw_events")'
        ),
        config={
            "materialized": "incremental",
            "incremental_strategy": "delete_insert",
            "cursor": "cursor_value",
            "cursor_type": test_case.cursor_type,
            "cursor_grain": test_case.cursor_grain,
            "cursor_inputs": {"raw_events": "cursor_value"},
        },
        ref_names=(),
    )

    unavailable_snapshot: WarehouseSnapshot = WarehouseSnapshot(
        cursor_snapshots={
            "fact_events": ModelCursorSnapshot(
                target_max=None,
                upstream_mins=(),
                upstream_maxes=(),
                expected_watermark_count=1,
                unavailable_watermark_tags=("fact_events__raw_events__max",),
            )
        }
    )
    snapshot: WarehouseSnapshot = (WarehouseSnapshot(), unavailable_snapshot)[
        test_case.snapshot_unavailable
    ]
    result: _ResolveResult = resolve_and_execute(
        model=model,
        snapshot=snapshot,
        model_locations={},
        source_map={
            "raw_events": SourceEntry(name="raw_events", schema="staging", table="raw_events")
        },
        source_warehouse_columns={},
        connection=connection,
        start_cursor_override=test_case.start_override,
        end_cursor_override=test_case.end_override,
    )

    assert len(result.rows) == test_case.expected_row_count
    assert test_case.expected_start_sql in result.resolved_sql
    assert test_case.expected_end_sql in result.resolved_sql


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveAndExecuteTestCase(
            description="view filter remains distinct from physical watermark relation",
            setup_sql=(
                "CREATE TABLE staging.raw_orders (event_id INTEGER, event_time TIMESTAMP)",
                "INSERT INTO staging.raw_orders VALUES "
                "(1, '2024-01-01'), (2, '2024-01-15'), (3, '2024-03-01')",
                "CREATE VIEW staging.orders_view AS SELECT * FROM staging.raw_orders",
            ),
            query_sql='SELECT event_id, event_time FROM __ref("orders_view")',
            model_config={
                "materialized": "incremental",
                "incremental_strategy": "delete_insert",
                "cursor": "event_time",
                "microbatch_strategy": "watermark",
                "cursor_watermark_mode": "all",
                "cursor_inputs": {
                    "orders_view": {"column": "event_time", "roles": ["filter"]},
                    "raw_orders": {"column": "event_time", "roles": ["watermark"]},
                },
            },
            ref_names=("orders_view",),
            expected_row_count=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_view_filter_and_physical_watermark_when_resolving_then_filters_only_view(
    test_case: ResolveAndExecuteTestCase,
    connection: Any,
) -> None:
    statement: str
    for statement in test_case.setup_sql:
        connection.execute(statement)
    model: CompiledModelView = build_model(
        name="fact_events",
        query_sql=test_case.query_sql,
        config=test_case.model_config,
        ref_names=test_case.ref_names,
    )
    snapshot: WarehouseSnapshot = WarehouseSnapshot(
        cursor_snapshots={
            "fact_events": ModelCursorSnapshot(
                target_max="2024-01-10 00:00:00",
                upstream_mins=("2024-01-01 00:00:00",),
                upstream_maxes=("2024-02-01 00:00:00",),
                expected_watermark_count=1,
            )
        }
    )

    result: _ResolveResult = resolve_and_execute(
        model=model,
        snapshot=snapshot,
        model_locations={
            "orders_view": CompiledRelationLocation(
                database=None,
                schema="staging",
                name="orders_view",
                qualified_name="staging.orders_view",
            )
        },
        source_map={
            "raw_orders": SourceEntry(name="raw_orders", schema="staging", table="raw_orders")
        },
        source_warehouse_columns={},
        connection=connection,
    )

    assert len(result.rows) == test_case.expected_row_count
    assert "staging.orders_view" in result.resolved_sql
    assert "WHERE event_time" in result.resolved_sql
    assert "staging.raw_orders" not in result.resolved_sql


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveWatermarkFailureTestCase(
            description="partial planning watermark results fail before SQL execution",
            unavailable_tags=("fact_events__raw_events__max",),
            expected_error_fragment="cannot work out its cursor window",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_unavailable_planning_watermark_when_resolving_then_fails_closed(
    test_case: ResolveWatermarkFailureTestCase,
    connection: Any,
) -> None:
    model: CompiledModelView = build_model(
        name="fact_events",
        query_sql='SELECT event_id, event_time FROM __source("raw_events")',
        config={
            "materialized": "incremental",
            "incremental_strategy": "delete_insert",
            "cursor": "event_time",
            "cursor_inputs": {"raw_events": "event_time"},
        },
        ref_names=(),
    )
    snapshot: WarehouseSnapshot = WarehouseSnapshot(
        cursor_snapshots={
            "fact_events": ModelCursorSnapshot(
                target_max="2024-01-15 00:00:00",
                upstream_mins=("2024-01-01 00:00:00",),
                upstream_maxes=(),
                expected_watermark_count=1,
                unavailable_watermark_tags=test_case.unavailable_tags,
            )
        }
    )

    with pytest.raises(PlannerInputError, match=test_case.expected_error_fragment):
        resolve_and_execute(
            model=model,
            snapshot=snapshot,
            model_locations={},
            source_map={
                "raw_events": SourceEntry(name="raw_events", schema="staging", table="raw_events")
            },
            source_warehouse_columns={},
            connection=connection,
        )


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveEmptyCursorInputsTestCase(
            description="incremental run reads no rows from the empty listed input",
            target_max="2024-01-15 00:00:00",
            target_relation="staging.fact_events",
            existing_relations=fact_events_relation(schema="staging"),
            replaces_relation=False,
            cursor_start=None,
            expected_window_fragment=(
                "event_time >= TIMESTAMP '1970-01-01T00:00:00' "
                "AND event_time < TIMESTAMP '1970-01-01T00:00:00'"
            ),
        ),
        ResolveEmptyCursorInputsTestCase(
            description="first build uses a zero-width window at cursor_start",
            target_max=None,
            target_relation=None,
            existing_relations={},
            replaces_relation=True,
            cursor_start="2024-01-01",
            expected_window_fragment=(
                "event_time >= TIMESTAMP '2024-01-01' AND event_time < TIMESTAMP '2024-01-01'"
            ),
        ),
        ResolveEmptyCursorInputsTestCase(
            description="first build ignores a same-named table in another schema",
            target_max=None,
            target_relation="staging.fact_events",
            existing_relations=fact_events_relation(schema="archive"),
            replaces_relation=True,
            cursor_start="2024-01-01",
            expected_window_fragment=(
                "event_time >= TIMESTAMP '2024-01-01' AND event_time < TIMESTAMP '2024-01-01'"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_empty_listed_input_when_resolving_then_window_selects_no_rows(
    test_case: ResolveEmptyCursorInputsTestCase,
    connection: Any,
) -> None:
    connection.execute("CREATE TABLE staging.raw_events (event_id INTEGER, event_time TIMESTAMP)")
    connection.execute("INSERT INTO staging.raw_events VALUES (1, '2024-01-20 00:00:00')")

    result: _ResolveResult = resolve_and_execute(
        model=build_empty_input_model(cursor_start=test_case.cursor_start),
        snapshot=build_empty_input_snapshot(
            target_max=test_case.target_max,
            target_relation=test_case.target_relation,
            existing_relations=test_case.existing_relations,
        ),
        model_locations={},
        source_map=raw_events_source_map(),
        source_warehouse_columns={},
        connection=connection,
        replaces_relation=test_case.replaces_relation,
    )

    assert test_case.expected_window_fragment in result.resolved_sql
    assert result.rows == []


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveWatermarkFailureTestCase(
            description="rebuilding an existing destination from empty inputs fails",
            unavailable_tags=("fact_events__raw_events__max",),
            expected_error_fragment=(
                "model 'fact_events' was not rebuilt: its cursor inputs have no rows "
                r"\(raw_events.event_time\)"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_empty_listed_input_when_replacing_existing_destination_then_fails(
    test_case: ResolveWatermarkFailureTestCase,
    connection: Any,
) -> None:
    with pytest.raises(PlannerInputError, match=test_case.expected_error_fragment) as exc_info:
        resolve_and_execute(
            model=build_empty_input_model(cursor_start=None),
            snapshot=build_empty_input_snapshot(
                target_max="2024-01-15 00:00:00",
                target_relation="staging.fact_events",
                existing_relations=fact_events_relation(schema="staging"),
            ),
            model_locations={},
            source_map=raw_events_source_map(),
            source_warehouse_columns={},
            connection=connection,
            replaces_relation=True,
        )

    assert exc_info.value.code == "S302"
    assert exc_info.value.help is not None
    assert "--start-cursor-ts and --end-cursor-ts" in exc_info.value.help


@pytest.mark.parametrize(
    "test_case",
    [
        ResolveSourceTestCase(
            description="resolves source with type enforcement CAST producing enforced column types",
            setup_sql=(
                "CREATE TABLE raw.payments (payment_id INTEGER, amount VARCHAR, note VARCHAR)",
                "INSERT INTO raw.payments VALUES (1, '99.50', 'tip'), (2, '200.00', 'refund')",
            ),
            query_sql='SELECT payment_id, amount, note FROM __source("raw_payments")',
            model_config={"materialized": "table", "schema": "staging"},
            source_map={
                "raw_payments": SourceEntry(
                    name="raw_payments",
                    schema="raw",
                    table="payments",
                    type_enforcement=True,
                    columns=(
                        SourceColumnEntry(name="payment_id", type="BIGINT"),
                        SourceColumnEntry(name="amount", type="DECIMAL"),
                    ),
                ),
            },
            source_warehouse_columns={
                "raw_payments": (
                    ColumnInfo(name="payment_id", type="INTEGER"),
                    ColumnInfo(name="amount", type="VARCHAR"),
                    ColumnInfo(name="note", type="VARCHAR"),
                ),
            },
            expected_row_count=2,
            expected_column_types={
                "payment_id": "BIGINT",
                "amount": "DECIMAL(18,3)",
                "note": "VARCHAR",
            },
        ),
        ResolveSourceTestCase(
            description="resolves source without enforcement preserving original column types",
            setup_sql=(
                "CREATE TABLE raw.events (event_id INTEGER, payload VARCHAR)",
                "INSERT INTO raw.events VALUES (1, 'click'), (2, 'view')",
            ),
            query_sql='SELECT event_id, payload FROM __source("raw_events")',
            model_config={"materialized": "table", "schema": "staging"},
            source_map={
                "raw_events": SourceEntry(
                    name="raw_events",
                    schema="raw",
                    table="events",
                ),
            },
            source_warehouse_columns={},
            expected_row_count=2,
            expected_column_types={"event_id": "INTEGER", "payload": "VARCHAR"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sources_when_resolving_and_executing_then_returns_expected_rows_and_types(
    test_case: ResolveSourceTestCase,
    connection: Any,
) -> None:
    statement: str
    for statement in test_case.setup_sql:
        connection.execute(statement)

    model: CompiledModelView = build_model(
        name="test_model",
        query_sql=test_case.query_sql,
        config=test_case.model_config,
        ref_names=(),
    )

    result: _ResolveResult = resolve_and_execute(
        model=model,
        snapshot=WarehouseSnapshot(),
        model_locations={},
        source_map=test_case.source_map,
        source_warehouse_columns=test_case.source_warehouse_columns,
        connection=connection,
    )

    assert len(result.rows) == test_case.expected_row_count
    col_name: str
    expected_type: str
    for col_name, expected_type in test_case.expected_column_types.items():
        assert result.column_types[col_name] == expected_type
