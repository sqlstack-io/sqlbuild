from __future__ import annotations

from dataclasses import replace

import pytest

from sqlbuild._native import (
    CloneSourcePlanEntry,
    FunctionPlanEntry,
    MaterializationType,
    ModelPlanEntry,
)
from sqlbuild.executor.clone.main.execute import execute_clone
from sqlbuild.executor.clone.models import (
    CloneExecutionInput,
    CloneExecutionResult,
    CloneItemResult,
    CloneSourceEntries,
)
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.observability import EventDispatcher, LifecycleEvent, dispatcher_scope
from tests.unit.src.sqlbuild.executor.clone._helpers.helpers import (
    FakeCloneAdapter,
    GatedCloneAdapter,
    build_clone_function_entry,
    build_clone_model_entry,
    build_clone_source_entry,
    event_positions,
)
from tests.unit.src.sqlbuild.executor.clone.main._test_types import (
    CloneConcurrencyTestCase,
    CloneDestinationTableTypeTestCase,
    CloneFailureTestCase,
    CloneFunctionDependencyTestCase,
    CloneOrderingTestCase,
    CloneRunIdentityTestCase,
    CloneSchemaPreparationTestCase,
    CloneStreamTestCase,
    CloneViewDependencyTestCase,
    InterleavedCloneGraphTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        CloneStreamTestCase(
            description="streams one on_item callback per relation with position and flow",
            model_names=("orders", "payments", "customers"),
            origin_schema="prod",
            destination_schema="dev",
            expected_positions=((1, 3), (2, 3), (3, 3)),
            expected_destination_relations=(
                "dev.orders",
                "dev.payments",
                "dev.customers",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_clone_entries_when_executing_then_streams_each_item(
    test_case: CloneStreamTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(
        supports_zero_copy=True, origin_names=test_case.model_names
    )
    origin_entries: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema=test_case.origin_schema, name=name)
        for name in test_case.model_names
    )
    destination_entries: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema=test_case.destination_schema, name=name)
        for name in test_case.model_names
    )
    streamed: list[tuple[int, int, str | None, str]] = []

    def _on_item(index: int, *, total: int, item: CloneItemResult) -> None:
        streamed.append((index, total, item.destination_relation, item.status.value))

    destination_connection: object = object()
    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=origin_entries,
            destination_model_entries=destination_entries,
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(),
            execution_order=tuple(entry.key for entry in destination_entries),
            adapter=adapter,
            destination_connection=destination_connection,
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            on_item=_on_item,
        )
    )

    assert tuple((index, total) for index, total, *_ in streamed) == test_case.expected_positions
    assert tuple(destination for *_, destination, _ in streamed) == (
        test_case.expected_destination_relations
    )
    assert all(status == CloneStatus.SUCCESS.value for *_, status in streamed)
    assert len(result.item_results) == len(test_case.model_names)
    assert adapter.used_connections
    assert all(connection is destination_connection for connection in adapter.used_connections)


@pytest.mark.parametrize(
    "test_case",
    [
        CloneDestinationTableTypeTestCase(
            description="permanent origins clone as transient only for transient destination models",
            model_names=("orders", "payments"),
            transient_model_names=frozenset({"orders"}),
            expected_clone_statements=(
                "CREATE SCHEMA IF NOT EXISTS dev",
                "DROP TABLE IF EXISTS dev.orders",
                "CREATE TRANSIENT TABLE dev.orders CLONE prod.orders",
                "DROP TABLE IF EXISTS dev.payments",
                "CREATE TABLE dev.payments CLONE prod.payments",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_transient_destination_models_when_cloning_then_clone_uses_destination_table_type(
    test_case: CloneDestinationTableTypeTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(
        supports_zero_copy=True, origin_names=test_case.model_names
    )
    destination_entries: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema="dev", name=name) for name in test_case.model_names
    )

    execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=tuple(
                build_clone_model_entry(schema="prod", name=name) for name in test_case.model_names
            ),
            destination_model_entries=destination_entries,
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(),
            execution_order=tuple(entry.key for entry in destination_entries),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            destination_transient_models=test_case.transient_model_names,
        )
    )

    assert tuple(adapter.executed_statements) == test_case.expected_clone_statements


@pytest.mark.parametrize(
    "test_case",
    (
        CloneRunIdentityTestCase(
            description="aggregate resource and transfer share clone run",
            expected_run_id="clone-run",
            expected_operation_names=(
                "clone_execution",
                "clone_relation_inspection",
                "clone_relation_transfer",
            ),
            expected_resource_terminal="resource_attempt_completed",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_direct_clone_when_executing_then_all_nested_events_use_clone_run(
    test_case: CloneRunIdentityTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(supports_zero_copy=True, origin_names=("orders",))
    origin_entry: ModelPlanEntry = build_clone_model_entry(schema="prod", name="orders")
    destination_entry: ModelPlanEntry = build_clone_model_entry(schema="dev", name="orders")
    events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=events.append, accepts_opaque=False)

    with dispatcher_scope(dispatcher):
        execute_clone(
            inputs=CloneExecutionInput(
                source_entries=CloneSourceEntries(),
                origin_model_entries=(origin_entry,),
                destination_model_entries=(destination_entry,),
                origin_seed_entries=(),
                destination_seed_entries=(),
                destination_function_entries=(),
                execution_order=(destination_entry.key,),
                adapter=adapter,
                destination_connection=object(),
                hard_copy=False,
                run_id=test_case.expected_run_id,
                query_change_tracking=False,
            )
        )

    assert events
    assert tuple(event.run_id for event in events) == (test_case.expected_run_id,) * len(events)
    operation_names: tuple[object, ...] = tuple(
        event.payload.get("operation_name") for event in events
    )
    assert all(name in operation_names for name in test_case.expected_operation_names)
    assert test_case.expected_resource_terminal in tuple(event.event_type for event in events)


@pytest.mark.parametrize(
    "test_case",
    (
        InterleavedCloneGraphTestCase(
            description="executes interleaved relations and functions in dependency order",
            expected_names=("orders", "add_one", "enriched_orders"),
            expected_actions=(
                CloneAction.CLONED,
                CloneAction.RECREATED_FUNCTION,
                CloneAction.RECREATED_VIEW,
            ),
            expected_function_statement="CREATE FUNCTION dev.add_one",
            expected_view_statement_fragment="VIEW dev.enriched_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_interleaved_clone_graph_when_executing_then_uses_plan_order(
    test_case: InterleavedCloneGraphTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(
        supports_zero_copy=True,
        origin_names=("orders", "enriched_orders"),
    )
    origin_table: ModelPlanEntry = build_clone_model_entry(schema="prod", name="orders")
    origin_view: ModelPlanEntry = replace(
        build_clone_model_entry(schema="prod", name="enriched_orders"),
        materialization_type=MaterializationType.VIEW,
    )
    destination_table: ModelPlanEntry = build_clone_model_entry(schema="dev", name="orders")
    destination_view: ModelPlanEntry = replace(
        build_clone_model_entry(schema="dev", name="enriched_orders"),
        materialization_type=MaterializationType.VIEW,
        resolved_sql="SELECT dev.add_one(*) FROM dev.orders",
    )
    function: FunctionPlanEntry = build_clone_function_entry(schema="dev", name="add_one")

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=(origin_table, origin_view),
            destination_model_entries=(destination_view, destination_table),
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(function,),
            execution_order=(destination_table.key, function.key, destination_view.key),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
        )
    )

    assert tuple(item.name for item in result.item_results) == test_case.expected_names
    assert tuple(item.action for item in result.item_results) == test_case.expected_actions
    executed_sql: str = "\n".join(adapter.executed_statements)
    function_statement_index: int = executed_sql.index(test_case.expected_function_statement)
    view_statement_index: int = executed_sql.index(test_case.expected_view_statement_fragment)
    assert function_statement_index < view_statement_index


@pytest.mark.parametrize(
    "test_case",
    (
        CloneSchemaPreparationTestCase(
            description="shared destination and distinct fingerprint schemas are prepared once",
            destination_schema="dev",
            fingerprint_schema="state",
            expected_schema_statements=(
                "CREATE SCHEMA IF NOT EXISTS dev",
                "CREATE SCHEMA IF NOT EXISTS state",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_clone_function_when_preparing_schemas_then_each_unique_schema_is_ensured_once(
    test_case: CloneSchemaPreparationTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(supports_zero_copy=True, origin_names=())
    function: FunctionPlanEntry = build_clone_function_entry(
        schema=test_case.destination_schema,
        name="add_one",
        fingerprint_schema=test_case.fingerprint_schema,
    )

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=(),
            destination_model_entries=(),
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(function,),
            execution_order=(function.key,),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
        )
    )

    assert result.item_results[0].status == CloneStatus.SUCCESS
    assert tuple(adapter.executed_statements[:2]) == test_case.expected_schema_statements


@pytest.mark.parametrize(
    "test_case",
    (
        CloneViewDependencyTestCase(
            description="missing origin view with available destination dependency is recreated",
            origin_names=("orders",),
            expected_actions=(CloneAction.CLONED, CloneAction.RECREATED_VIEW),
            expected_view_statement_count=1,
            expected_view_statement_fragment=(
                "CREATE OR REPLACE VIEW dev.order_summary AS SELECT * FROM dev.orders"
            ),
            expected_view_message=None,
        ),
        CloneViewDependencyTestCase(
            description="view with missing destination dependency is skipped clearly",
            origin_names=(),
            expected_actions=(
                CloneAction.WARNING_MISSING_SOURCE,
                CloneAction.SKIPPED_MISSING_DEPENDENCY,
            ),
            expected_view_statement_count=0,
            expected_view_statement_fragment="",
            expected_view_message="missing destination dependencies: dev.orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_view_clone_when_checking_destination_dependencies_then_recreates_only_when_ready(
    test_case: CloneViewDependencyTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(
        supports_zero_copy=True,
        origin_names=test_case.origin_names,
    )
    origin_table: ModelPlanEntry = build_clone_model_entry(schema="prod", name="orders")
    origin_view: ModelPlanEntry = replace(
        build_clone_model_entry(schema="prod", name="order_summary"),
        materialization_type=MaterializationType.VIEW,
    )
    destination_table: ModelPlanEntry = build_clone_model_entry(schema="dev", name="orders")
    destination_view: ModelPlanEntry = replace(
        build_clone_model_entry(schema="dev", name="order_summary"),
        materialization_type=MaterializationType.VIEW,
        resolved_sql="SELECT * FROM dev.orders",
    )

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=(origin_table, origin_view),
            destination_model_entries=(destination_table, destination_view),
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(),
            execution_order=(destination_table.key, destination_view.key),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            upstream_deps={destination_view.key: (destination_table.key,)},
            dependency_locations={
                destination_table.key: destination_table.destination,
                destination_view.key: destination_view.destination,
            },
        )
    )

    assert tuple(item.action for item in result.item_results) == test_case.expected_actions
    executed_sql: str = "\n".join(adapter.executed_statements)
    view_statement_count: int = sum(
        statement.startswith("CREATE OR REPLACE VIEW") for statement in adapter.executed_statements
    )
    assert view_statement_count == test_case.expected_view_statement_count
    assert test_case.expected_view_statement_fragment in executed_sql
    assert result.item_results[-1].message == test_case.expected_view_message


@pytest.mark.parametrize(
    "test_case",
    (
        CloneFunctionDependencyTestCase(
            description="function with missing destination dependency is skipped clearly",
            expected_actions=(
                CloneAction.WARNING_MISSING_SOURCE,
                CloneAction.SKIPPED_MISSING_DEPENDENCY,
            ),
            expected_function_statement_count=0,
            expected_function_message="missing destination dependencies: dev.orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_function_clone_when_dependency_is_missing_then_skips_function_execution(
    test_case: CloneFunctionDependencyTestCase,
) -> None:
    adapter: FakeCloneAdapter = FakeCloneAdapter(supports_zero_copy=True, origin_names=())
    origin_table: ModelPlanEntry = build_clone_model_entry(schema="prod", name="orders")
    destination_table: ModelPlanEntry = build_clone_model_entry(schema="dev", name="orders")
    function: FunctionPlanEntry = build_clone_function_entry(schema="dev", name="order_count")

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=(origin_table,),
            destination_model_entries=(destination_table,),
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(function,),
            execution_order=(destination_table.key, function.key),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            upstream_deps={function.key: (destination_table.key,)},
            dependency_locations={
                destination_table.key: destination_table.destination,
                function.key: function.destination,
            },
        )
    )

    function_statement_count: int = sum(
        statement.startswith("CREATE FUNCTION") for statement in adapter.executed_statements
    )
    assert tuple(item.action for item in result.item_results) == test_case.expected_actions
    assert function_statement_count == test_case.expected_function_statement_count
    assert result.item_results[-1].message == test_case.expected_function_message


@pytest.mark.parametrize(
    "test_case",
    (
        CloneConcurrencyTestCase(
            description="a limit of 4 clones four tables at once and never a fifth",
            table_count=8,
            concurrency=4,
            parties=4,
            expected_peak=4,
            expected_opened=3,
        ),
        CloneConcurrencyTestCase(
            description="an explicit limit of 1 clones one table at a time on one connection",
            table_count=3,
            concurrency=1,
            parties=1,
            expected_peak=1,
            expected_opened=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_clone_limit_when_executing_then_at_most_that_many_tables_clone_at_once(
    test_case: CloneConcurrencyTestCase,
) -> None:
    names: tuple[str, ...] = tuple(f"orders_{index}" for index in range(test_case.table_count))
    adapter: GatedCloneAdapter = GatedCloneAdapter(origin_names=names, parties=test_case.parties)
    destination_entries: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema="dev", name=name) for name in names
    )

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(),
            origin_model_entries=tuple(
                build_clone_model_entry(schema="prod", name=name) for name in names
            ),
            destination_model_entries=destination_entries,
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(),
            execution_order=tuple(entry.key for entry in destination_entries),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            concurrency=test_case.concurrency,
            connection_config={},
        )
    )

    assert (
        tuple(item.action for item in result.item_results),
        adapter.peak,
        adapter.opened,
    ) == (
        (CloneAction.CLONED,) * test_case.table_count,
        test_case.expected_peak,
        test_case.expected_opened,
    )


@pytest.mark.parametrize(
    "test_case",
    (
        CloneFailureTestCase(
            description="tables already cloning when another clone's connection fails are reported",
            table_count=4,
            refused_connection=1,
            expected_reported=3,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_concurrent_clones_when_one_fails_then_the_others_in_flight_are_still_reported(
    test_case: CloneFailureTestCase,
) -> None:
    names: tuple[str, ...] = tuple(f"orders_{index}" for index in range(test_case.table_count))
    adapter: GatedCloneAdapter = GatedCloneAdapter(
        origin_names=names,
        parties=test_case.table_count - 1,
        refused_connection=test_case.refused_connection,
    )
    destination_entries: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema="dev", name=name) for name in names
    )
    reported: list[CloneItemResult] = []

    with pytest.raises(ConnectionError, match="refused"):
        _ = execute_clone(
            inputs=CloneExecutionInput(
                source_entries=CloneSourceEntries(),
                origin_model_entries=tuple(
                    build_clone_model_entry(schema="prod", name=name) for name in names
                ),
                destination_model_entries=destination_entries,
                origin_seed_entries=(),
                destination_seed_entries=(),
                destination_function_entries=(),
                execution_order=tuple(entry.key for entry in destination_entries),
                adapter=adapter,
                destination_connection=object(),
                hard_copy=False,
                run_id="clone-run",
                query_change_tracking=False,
                on_item=lambda **call: reported.append(call["item"]),
                concurrency=test_case.table_count,
                connection_config={},
            )
        )

    assert (
        len(reported),
        {item.action for item in reported},
    ) == (test_case.expected_reported, {CloneAction.CLONED})


@pytest.mark.parametrize(
    "test_case",
    (
        CloneOrderingTestCase(
            description="sources clone first and a view waits for the table it reads",
            concurrency=4,
            expected_before=(
                (
                    ("end", "CREATE TABLE dev.raw_orders CLONE prod.raw_orders"),
                    ("start", "CREATE TABLE dev.orders CLONE prod.orders"),
                ),
                (
                    ("end", "CREATE TABLE dev.raw_orders CLONE prod.raw_orders"),
                    ("start", "CREATE TABLE dev.customers CLONE prod.customers"),
                ),
                (
                    ("end", "CREATE TABLE dev.orders CLONE prod.orders"),
                    (
                        "start",
                        "CREATE OR REPLACE VIEW dev.order_summary AS SELECT * FROM dev.orders",
                    ),
                ),
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_sources_tables_and_a_view_when_cloning_concurrently_then_each_waits_for_what_it_needs(
    test_case: CloneOrderingTestCase,
) -> None:
    reports: list[tuple[str, str]] = []
    adapter: GatedCloneAdapter = GatedCloneAdapter(
        origin_names=("raw_orders", "orders", "customers"), parties=1
    )
    source: CloneSourcePlanEntry = build_clone_source_entry(schema="dev", name="raw_orders")
    tables: tuple[ModelPlanEntry, ...] = tuple(
        build_clone_model_entry(schema="dev", name=name) for name in ("orders", "customers")
    )
    view: ModelPlanEntry = replace(
        build_clone_model_entry(schema="dev", name="order_summary"),
        materialization_type=MaterializationType.VIEW,
        resolved_sql="SELECT * FROM dev.orders",
    )

    result: CloneExecutionResult = execute_clone(
        inputs=CloneExecutionInput(
            source_entries=CloneSourceEntries(
                origin=(build_clone_source_entry(schema="prod", name="raw_orders"),),
                destination=(source,),
            ),
            origin_model_entries=(
                *(
                    build_clone_model_entry(schema="prod", name=name)
                    for name in ("orders", "customers")
                ),
                replace(
                    build_clone_model_entry(schema="prod", name="order_summary"),
                    materialization_type=MaterializationType.VIEW,
                ),
            ),
            destination_model_entries=(*tables, view),
            origin_seed_entries=(),
            destination_seed_entries=(),
            destination_function_entries=(),
            execution_order=(source.key, tables[0].key, tables[1].key, view.key),
            adapter=adapter,
            destination_connection=object(),
            hard_copy=False,
            run_id="clone-run",
            query_change_tracking=False,
            upstream_deps={view.key: (tables[0].key,)},
            dependency_locations={tables[0].key: tables[0].destination},
            on_item_start=lambda *, name: reports.append(("start", name)),
            on_item=lambda **call: reports.append(("finish", call["item"].name)),
            concurrency=test_case.concurrency,
            connection_config={},
        )
    )

    positions: dict[tuple[str, str], int] = event_positions(adapter.events)
    names: tuple[str, ...] = ("raw_orders", "orders", "customers", "order_summary")
    assert (
        [positions[first] < positions[second] for first, second in test_case.expected_before],
        [reports.count(("start", name)) for name in names],
        [reports.index(("start", name)) < reports.index(("finish", name)) for name in names],
    ) == (
        [True] * len(test_case.expected_before),
        [1] * len(names),
        [True] * len(names),
    ), (adapter.events, reports, result.item_results)
