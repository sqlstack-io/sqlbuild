"""A build pauses the dynamic models it touches, records its hold, and resumes them at the end."""

from __future__ import annotations

import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import PlanOutput
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.executor.build.models import (
    BuildCallbacks,
    BuildExecutionResult,
    BuildRuntimeParams,
)
from sqlbuild.executor.build.types import BuildStatus
from sqlbuild.executor.dynamic_pauses._helpers.sql import insert_sql
from sqlbuild.executor.dynamic_pauses.classes.dynamic_hold import DynamicHold
from sqlbuild.executor.dynamic_pauses.main.hold_dynamic_models import (
    hold_dynamic_models,
)
from sqlbuild.executor.dynamic_pauses.models import DynamicPauseEvent
from sqlbuild.executor.dynamic_pauses.types import DynamicPauseEventType, StateLocation
from tests.integration.src.sqlbuild.executor.dynamic_pauses._test_types import (
    ConcurrentHoldTestCase,
    CreatedModelHoldTestCase,
    DroppedSchedulerConnectionTestCase,
    FirstBuildTestCase,
    HeartbeatTestCase,
    HoldRefusalTestCase,
    HoldTakeoverTestCase,
    LateCommitTestCase,
    LifecycleLineTestCase,
    PauseLeaseTestCase,
    TakenOverPauseTestCase,
    TakenOverReleaseTestCase,
)
from tests.integration.src.sqlbuild.executor.dynamic_pauses.helpers import (
    TOTALS_QUERY,
    LeaseProject,
    PausingDuckDbAdapter,
    build_lease_project,
    dropping_scheduler_connection_after_nodes,
    lease_project_case,
    lease_runtime,
    pause_events,
    pause_table_names,
    plan_lease_project,
    refuse_insert,
)

_ORDERS: str = "SELECT 1 AS order_id"
_MORE_ORDERS: str = "SELECT 1 AS order_id UNION ALL SELECT 2"
_REPORT: dict[str, str] = {"order_report": "staging"}
_FIRST_HOLD: tuple[tuple[str, str, str, str], ...] = (
    ("paused", "first_run", "first_run", "daily_totals"),
    ("resumed", "first_run", "first_run", "daily_totals"),
)
_SECOND_HOLD: tuple[tuple[str, str, str, str], ...] = (
    ("paused", "second_run", "second_run", "daily_totals"),
    ("resumed", "second_run", "second_run", "daily_totals"),
)
_TAKEN_OVER: tuple[tuple[str, str, str, str], ...] = (
    ("paused", "dead_run", "dead_run", "daily_totals"),
    ("paused", "first_run", "first_run", "daily_totals"),
    ("paused", "second_run", "second_run", "daily_totals"),
    ("resumed", "dead_run", "second_run", "daily_totals"),
    ("resumed", "first_run", "first_run", "daily_totals"),
    ("resumed", "second_run", "second_run", "daily_totals"),
)


@pytest.mark.parametrize(
    "test_case",
    [
        FirstBuildTestCase(
            description="a created model is paused for the build and resumed at its end",
            pause_dynamic=False,
            expected_operations=(
                ("create", "daily_totals"),
                ("suspend", "daily_totals"),
                ("resume", "daily_totals"),
            ),
            expected_states={"daily_totals": "ACTIVE"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_first_build_when_creating_dynamic_model_then_pauses_it_until_the_end(
    test_case: FirstBuildTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run", pause_dynamic=test_case.pause_dynamic),
        database_path=database_path,
    )

    assert result.status == BuildStatus.SUCCESS
    assert tuple(adapter.operations) == test_case.expected_operations
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(_FIRST_HOLD)


@pytest.mark.parametrize(
    "test_case",
    [
        DroppedSchedulerConnectionTestCase(
            description="the hold resumes on the connection that replaced a dropped one",
            expected_states={"daily_totals": "ACTIVE"},
            expected_events=_FIRST_HOLD,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_scheduler_connection_dropped_after_the_nodes_when_releasing_then_resumes(
    test_case: DroppedSchedulerConnectionTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    dropping_scheduler_connection_after_nodes(monkeypatch=monkeypatch)

    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run", pause_dynamic=False),
        database_path=database_path,
    )
    reader: Any = adapter.connect({"database": str(database_path)})

    assert result.status == BuildStatus.SUCCESS
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=reader) == sorted(test_case.expected_events)
    adapter.close(reader)


@pytest.mark.parametrize(
    "test_case",
    [
        PauseLeaseTestCase(
            description="a build of the dynamic model alone writes nothing it reads",
            second_select=("daily_totals",),
            second_orders_query=_ORDERS,
            second_totals_query=TOTALS_QUERY,
            report_locations={},
            refresh_on_build=False,
            states_before_second={},
            expected_operations=(),
            expected_events=_FIRST_HOLD,
        ),
        PauseLeaseTestCase(
            description="a rebuilt upstream pauses the model for the build",
            second_select=(),
            second_orders_query=_MORE_ORDERS,
            second_totals_query=TOTALS_QUERY,
            report_locations={},
            refresh_on_build=False,
            states_before_second={},
            expected_operations=(("suspend", "daily_totals"), ("resume", "daily_totals")),
            expected_events=(*_FIRST_HOLD, *_SECOND_HOLD),
        ),
        PauseLeaseTestCase(
            description="a model a person suspended is neither paused nor resumed",
            second_select=(),
            second_orders_query=_MORE_ORDERS,
            second_totals_query=TOTALS_QUERY,
            report_locations={},
            refresh_on_build=False,
            states_before_second={"daily_totals": "SUSPENDED"},
            expected_operations=(),
            expected_events=_FIRST_HOLD,
        ),
        PauseLeaseTestCase(
            description="a model a person suspended stays suspended when it is recreated",
            second_select=(),
            second_orders_query=_ORDERS,
            second_totals_query="SELECT count(*) + 0 AS orders FROM staging.orders",
            report_locations={},
            refresh_on_build=False,
            states_before_second={"daily_totals": "SUSPENDED"},
            expected_operations=(("create", "daily_totals"), ("suspend", "daily_totals")),
            expected_events=_FIRST_HOLD,
        ),
        PauseLeaseTestCase(
            description="a table built from the model refreshes it first",
            second_select=(),
            second_orders_query=_MORE_ORDERS,
            second_totals_query=TOTALS_QUERY,
            report_locations=_REPORT,
            refresh_on_build=False,
            states_before_second={},
            expected_operations=(
                ("suspend", "daily_totals"),
                ("refresh", "daily_totals"),
                ("resume", "daily_totals"),
            ),
            expected_events=(*_FIRST_HOLD, *_SECOND_HOLD),
        ),
        PauseLeaseTestCase(
            description="refresh_on_build refreshes a kept model",
            second_select=(),
            second_orders_query=_MORE_ORDERS,
            second_totals_query=TOTALS_QUERY,
            report_locations={},
            refresh_on_build=True,
            states_before_second={},
            expected_operations=(
                ("suspend", "daily_totals"),
                ("refresh", "daily_totals"),
                ("resume", "daily_totals"),
            ),
            expected_events=(*_FIRST_HOLD, *_SECOND_HOLD),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_built_dynamic_model_when_building_again_then_pauses_only_what_it_touches(
    test_case: PauseLeaseTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_ORDERS,
            report_locations=test_case.report_locations,
            refresh_on_build=test_case.refresh_on_build,
        ),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    adapter.operations.clear()
    adapter.states.update(test_case.states_before_second)

    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=test_case.second_orders_query,
            report_locations=test_case.report_locations,
            refresh_on_build=test_case.refresh_on_build,
            totals_query=test_case.second_totals_query,
        ),
        runtime=lease_runtime(run_id="second_run"),
        database_path=database_path,
        select=test_case.second_select,
    )

    assert result.status == BuildStatus.SUCCESS
    assert tuple(adapter.operations) == test_case.expected_operations
    assert pause_events(connection=connection) == sorted(test_case.expected_events)


@pytest.mark.parametrize(
    "test_case",
    [
        FirstBuildTestCase(
            description="a pause_dynamic target leaves models suspended and records nothing",
            pause_dynamic=True,
            expected_operations=(("refresh", "daily_totals"),),
            expected_states={"daily_totals": "SUSPENDED"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_pause_dynamic_target_when_building_then_models_stay_suspended_and_refresh(
    test_case: FirstBuildTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    paused: BuildRuntimeParams = lease_runtime(
        run_id="first_run", pause_dynamic=test_case.pause_dynamic
    )
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=paused,
        database_path=database_path,
    )
    first: list[tuple[str, str]] = list(adapter.operations)
    adapter.operations.clear()

    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
        ),
        runtime=paused,
        database_path=database_path,
    )

    assert result.status == BuildStatus.SUCCESS
    assert first == [("create", "daily_totals"), ("suspend", "daily_totals")]
    assert tuple(adapter.operations) == test_case.expected_operations
    assert adapter.states == test_case.expected_states
    assert pause_table_names(connection=connection) == []


@pytest.mark.parametrize(
    "test_case",
    [
        HoldTakeoverTestCase(
            description="a hold silent past the grace is taken over",
            grace_seconds=0,
            ignore_grace=False,
            allow_ignore_grace=False,
            expected_operations=(("resume", "daily_totals"),),
            expected_events=_TAKEN_OVER,
        ),
        HoldTakeoverTestCase(
            description="--ignore-dynamic-grace takes over a live hold when the project allows",
            grace_seconds=1800,
            ignore_grace=True,
            allow_ignore_grace=True,
            expected_operations=(("resume", "daily_totals"),),
            expected_events=_TAKEN_OVER,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_hold_of_a_stopped_build_when_building_then_takes_it_over_and_resumes_at_the_end(
    test_case: HoldTakeoverTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    changed: LeaseProject = lease_project_case(
        orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
    )
    dead: DynamicHold | None = hold_dynamic_models(
        plan=plan_lease_project(adapter=adapter, connection=connection, case=changed),
        adapter=adapter,
        runtime=lease_runtime(run_id="dead_run"),
        connection_config={"database": str(database_path)},
    )
    assert dead is not None
    dead.acquire(connection=connection, on_progress=None)
    adapter.operations.clear()

    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=changed,
        runtime=lease_runtime(
            run_id="second_run",
            dynamic_heartbeat_grace_seconds=test_case.grace_seconds,
            ignore_dynamic_grace=test_case.ignore_grace,
            allow_ignore_dynamic_grace=test_case.allow_ignore_grace,
        ),
        database_path=database_path,
    )

    assert result.status == BuildStatus.SUCCESS
    assert tuple(adapter.operations) == test_case.expected_operations
    assert adapter.states == {"daily_totals": "ACTIVE"}
    assert pause_events(connection=connection) == sorted(test_case.expected_events)


@pytest.mark.parametrize(
    "test_case",
    [
        HoldRefusalTestCase(
            description="a live hold stops the build and names the run holding it",
            grace_seconds=1800,
            ignore_grace=False,
            allow_ignore_grace=False,
            expected_code="A718",
            expected_message_fragment="dead_run",
        ),
        HoldRefusalTestCase(
            description="--ignore-dynamic-grace needs allow_ignore_grace",
            grace_seconds=1800,
            ignore_grace=True,
            allow_ignore_grace=False,
            expected_code="A719",
            expected_message_fragment="allow_ignore_grace",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_live_hold_when_building_then_stops_before_any_change(
    test_case: HoldRefusalTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    changed: LeaseProject = lease_project_case(
        orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
    )
    dead: DynamicHold | None = hold_dynamic_models(
        plan=plan_lease_project(adapter=adapter, connection=connection, case=changed),
        adapter=adapter,
        runtime=lease_runtime(run_id="dead_run"),
        connection_config={"database": str(database_path)},
    )
    assert dead is not None
    dead.acquire(connection=connection, on_progress=None)
    adapter.operations.clear()

    with pytest.raises(AdapterUserError) as raised:
        _ = build_lease_project(
            adapter=adapter,
            connection=connection,
            case=changed,
            runtime=lease_runtime(
                run_id="second_run",
                dynamic_heartbeat_grace_seconds=test_case.grace_seconds,
                ignore_dynamic_grace=test_case.ignore_grace,
                allow_ignore_dynamic_grace=test_case.allow_ignore_grace,
            ),
            database_path=database_path,
        )

    assert raised.value.code == test_case.expected_code
    assert test_case.expected_message_fragment in str(raised.value)
    assert adapter.operations == []
    assert connection.execute("SELECT count(*) FROM staging.orders").fetchall() == [(1,)]


@pytest.mark.parametrize(
    "test_case",
    [
        HeartbeatTestCase(
            description="a hold beats on its own connection while the build runs",
            heartbeat_seconds=0.05,
            wait_seconds=0.4,
            expected_min_beats=2,
        ),
        HeartbeatTestCase(
            description="a hold beats as soon as it is taken, not one interval later",
            heartbeat_seconds=30.0,
            wait_seconds=0.3,
            expected_min_beats=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_held_models_when_build_runs_then_heartbeat_writes_on_its_own_connection(
    test_case: HeartbeatTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    changed: LeaseProject = lease_project_case(
        orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
    )
    hold: DynamicHold | None = hold_dynamic_models(
        plan=plan_lease_project(adapter=adapter, connection=connection, case=changed),
        adapter=adapter,
        runtime=lease_runtime(run_id="beating_run"),
        connection_config={"database": str(database_path)},
        heartbeat_seconds=test_case.heartbeat_seconds,
    )
    assert hold is not None

    hold.acquire(connection=connection, on_progress=None)
    time.sleep(test_case.wait_seconds)
    hold.release(connection=connection)

    beats: list[tuple[Any, ...]] = connection.execute(
        "SELECT count(*) FROM staging._sqlbuild_dynamic_pauses "
        "WHERE event_type = 'heartbeat' AND run_id = 'beating_run'"
    ).fetchall()
    assert beats[0][0] >= test_case.expected_min_beats


@pytest.mark.parametrize(
    "test_case",
    [
        LifecycleLineTestCase(
            description="a model suspended outside SQLBuild is reported on the build's output",
            states_before_second={"daily_totals": "SUSPENDED"},
            expected_line=(
                "Warning: dynamic model daily_totals was paused outside SQLBuild; it stays paused"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_build_output_when_hold_reports_then_line_reaches_the_lifecycle_writer(
    test_case: LifecycleLineTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    adapter.states.update(test_case.states_before_second)
    lines: list[str] = []

    result: BuildExecutionResult = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
        ),
        runtime=lease_runtime(run_id="second_run"),
        database_path=database_path,
        callbacks=BuildCallbacks(on_lifecycle_progress=lines.append),
    )

    assert result.status == BuildStatus.SUCCESS
    assert test_case.expected_line in lines


@pytest.mark.parametrize(
    "test_case",
    [
        TakenOverReleaseTestCase(
            description="a build whose hold was taken over leaves the model to the new holder",
            expected_release_operations=(),
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "first_run", "first_run", "daily_totals"),
                ("paused", "second_run", "second_run", "daily_totals"),
                ("paused", "slow_run", "slow_run", "daily_totals"),
                ("resumed", "first_run", "first_run", "daily_totals"),
                ("resumed", "slow_run", "second_run", "daily_totals"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_hold_taken_over_when_first_build_releases_then_it_resumes_nothing(
    test_case: TakenOverReleaseTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    changed: LeaseProject = lease_project_case(
        orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
    )
    plan: PlanOutput = plan_lease_project(adapter=adapter, connection=connection, case=changed)
    holds: list[DynamicHold] = []
    for runtime in (
        lease_runtime(run_id="slow_run"),
        lease_runtime(
            run_id="second_run",
            ignore_dynamic_grace=True,
            allow_ignore_dynamic_grace=True,
        ),
    ):
        hold: DynamicHold | None = hold_dynamic_models(
            plan=plan,
            adapter=adapter,
            runtime=runtime,
            connection_config={"database": str(database_path)},
        )
        assert hold is not None
        hold.acquire(connection=connection, on_progress=None)
        holds.append(hold)
    adapter.operations.clear()

    holds[0].release(connection=connection)

    assert tuple(adapter.operations) == test_case.expected_release_operations
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(test_case.expected_events)
    holds[1].release(connection=connection)


@pytest.mark.parametrize(
    "test_case",
    [
        ConcurrentHoldTestCase(
            description="of two builds pausing a model at once, the later one backs out",
            expected_code="A718",
            expected_winner="early_run",
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "first_run", "first_run", "daily_totals"),
                ("paused", "late_run", "late_run", "daily_totals"),
                ("resumed", "first_run", "first_run", "daily_totals"),
                ("resumed", "late_run", "late_run", "daily_totals"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_builds_pausing_together_when_both_record_a_pause_then_only_the_earliest_holds(
    test_case: ConcurrentHoldTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
        ),
    )
    early: DynamicHold | None = hold_dynamic_models(
        plan=plan,
        adapter=adapter,
        runtime=lease_runtime(run_id="early_run"),
        connection_config={"database": str(database_path)},
    )
    late: DynamicHold | None = hold_dynamic_models(
        plan=plan,
        adapter=adapter,
        runtime=lease_runtime(run_id="late_run"),
        connection_config={"database": str(database_path)},
    )
    assert early is not None
    assert late is not None
    read_state: Callable[..., str | None] = late._state

    def state_then_rival_acquires(*, connection: Any, name: str) -> str | None:
        state: str | None = read_state(connection=connection, name=name)
        early.acquire(connection=connection, on_progress=None)
        adapter.operations.clear()
        return state

    late._state = state_then_rival_acquires  # ty: ignore[invalid-assignment]

    with pytest.raises(AdapterUserError) as raised:
        with late.holding(connection=lambda: connection, on_progress=None):
            pass

    assert raised.value.code == test_case.expected_code
    assert test_case.expected_winner in str(raised.value)
    assert adapter.operations == []
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(test_case.expected_events)
    early.release(connection=connection)


@pytest.mark.parametrize(
    "test_case",
    [
        CreatedModelHoldTestCase(
            description="of two builds creating a model, the later one backs out",
            refused_events=(),
            rival_closes=(),
            expected_release_operations=(),
            expected_code="A718",
            expected_message_fragments=("early_run",),
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "late_run", "late_run", "daily_totals"),
                ("resumed", "late_run", "late_run", "daily_totals"),
            ),
        ),
        CreatedModelHoldTestCase(
            description="a failed close of the later pause is reported with the hold",
            refused_events=(DynamicPauseEventType.RESUMED,),
            rival_closes=(),
            expected_release_operations=(),
            expected_code="A718",
            expected_message_fragments=("early_run", "pause table is read-only"),
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "late_run", "late_run", "daily_totals"),
            ),
        ),
        CreatedModelHoldTestCase(
            description="when the earlier build backs out too, the later one resumes the model",
            refused_events=(),
            rival_closes=("daily_totals",),
            expected_release_operations=(("resume", "daily_totals"),),
            expected_code="A718",
            expected_message_fragments=("early_run",),
            expected_states={"daily_totals": "ACTIVE"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "late_run", "late_run", "daily_totals"),
                ("resumed", "early_run", "early_run", "daily_totals"),
                ("resumed", "late_run", "late_run", "daily_totals"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_builds_creating_a_model_when_both_pause_it_then_only_the_earliest_holds(
    test_case: CreatedModelHoldTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
    )
    holds: dict[str, DynamicHold] = {}
    for run_id in ("early_run", "late_run"):
        hold: DynamicHold | None = hold_dynamic_models(
            plan=plan,
            adapter=adapter,
            runtime=lease_runtime(run_id=run_id),
            connection_config={"database": str(database_path)},
        )
        assert hold is not None
        hold.acquire(connection=connection, on_progress=None)
        holds[run_id] = hold
    late: DynamicHold = holds["late_run"]
    recorders: dict[tuple[DynamicPauseEventType, ...], Callable[..., None]] = {
        (): late._record,
        **{(event_type,): late._record for event_type in DynamicPauseEventType},
        **{(event_type,): refuse_insert for event_type in test_case.refused_events},
    }

    def record_or_refuse(*, connection: Any, events: tuple[DynamicPauseEvent, ...]) -> None:
        recorders[tuple(event.event_type for event in events)](connection=connection, events=events)

    late._record = record_or_refuse  # ty: ignore[invalid-assignment]
    adapter.states["daily_totals"] = "ACTIVE"
    holds["early_run"].after_create(connection=connection, name="daily_totals")
    adapter.states["daily_totals"] = "ACTIVE"

    with pytest.raises(AdapterUserError) as raised:
        late.after_create(connection=connection, name="daily_totals")
    early: DynamicHold = holds["early_run"]
    early._record(
        connection=connection,
        events=tuple(
            early._own(event_type=DynamicPauseEventType.RESUMED, name=name)
            for name in test_case.rival_closes
        ),
    )
    adapter.operations.clear()
    late.release(connection=connection)

    assert raised.value.code == test_case.expected_code
    for fragment in test_case.expected_message_fragments:
        assert fragment in str(raised.value)
    assert tuple(adapter.operations) == test_case.expected_release_operations
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(test_case.expected_events)
    holds["early_run"].release(connection=connection)


@pytest.mark.parametrize(
    "test_case",
    [
        LateCommitTestCase(
            description="a build whose pause commits after a rival read the table backs out",
            expected_code="A718",
            expected_rival="late_run",
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "first_run", "first_run", "daily_totals"),
                ("paused", "late_run", "late_run", "daily_totals"),
                ("resumed", "early_run", "early_run", "daily_totals"),
                ("resumed", "first_run", "first_run", "daily_totals"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_pause_committing_late_when_rival_paused_meanwhile_then_the_late_one_backs_out(
    test_case: LateCommitTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
        ),
    )
    holds: dict[str, DynamicHold] = {}
    for run_id in ("early_run", "late_run"):
        hold: DynamicHold | None = hold_dynamic_models(
            plan=plan,
            adapter=adapter,
            runtime=lease_runtime(run_id=run_id),
            connection_config={"database": str(database_path)},
        )
        assert hold is not None
        holds[run_id] = hold
    early: DynamicHold = holds["early_run"]
    location: StateLocation | None = early._state_location
    assert location is not None
    now: str = adapter.render_current_utc_timestamp()

    def commit_after_rival(*, connection: Any, events: tuple[DynamicPauseEvent, ...]) -> None:
        started: Any = connection.execute(f"SELECT {now}").fetchone()[0]
        holds["late_run"].acquire(connection=connection, on_progress=None)
        adapter.execute(
            connection=connection,
            sql=insert_sql(adapter=adapter, location=location, events=events).replace(
                now, f"TIMESTAMP '{started.isoformat()}'"
            ),
        )

    recorders: dict[tuple[DynamicPauseEventType, ...], Callable[..., None]] = {
        (): early._record,
        (DynamicPauseEventType.PAUSED,): commit_after_rival,
        (DynamicPauseEventType.RESUMED,): early._record,
    }

    def record_committing_late(*, connection: Any, events: tuple[DynamicPauseEvent, ...]) -> None:
        recorders[tuple(event.event_type for event in events)](connection=connection, events=events)

    early._record = record_committing_late  # ty: ignore[invalid-assignment]

    with pytest.raises(AdapterUserError) as raised:
        early.acquire(connection=connection, on_progress=None)

    assert raised.value.code == test_case.expected_code
    assert test_case.expected_rival in str(raised.value)
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(test_case.expected_events)
    holds["late_run"].release(connection=connection)


@pytest.mark.parametrize(
    "test_case",
    [
        TakenOverPauseTestCase(
            description="a build whose pause is taken over before it reads back backs out",
            expected_code="A718",
            expected_rival="taker_run",
            expected_states={"daily_totals": "SUSPENDED"},
            expected_events=(
                ("paused", "early_run", "early_run", "daily_totals"),
                ("paused", "first_run", "first_run", "daily_totals"),
                ("paused", "taker_run", "taker_run", "daily_totals"),
                ("resumed", "early_run", "early_run", "daily_totals"),
                ("resumed", "early_run", "taker_run", "daily_totals"),
                ("resumed", "first_run", "first_run", "daily_totals"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_pause_taken_over_before_read_back_when_acquiring_then_the_build_backs_out(
    test_case: TakenOverPauseTestCase,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    database_path: Path,
) -> None:
    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(orders_query=_ORDERS, report_locations={}, refresh_on_build=False),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query=_MORE_ORDERS, report_locations={}, refresh_on_build=False
        ),
    )
    holds: dict[str, DynamicHold] = {}
    for runtime in (
        lease_runtime(run_id="early_run"),
        lease_runtime(
            run_id="taker_run", ignore_dynamic_grace=True, allow_ignore_dynamic_grace=True
        ),
    ):
        hold: DynamicHold | None = hold_dynamic_models(
            plan=plan,
            adapter=adapter,
            runtime=runtime,
            connection_config={"database": str(database_path)},
        )
        assert hold is not None
        holds[runtime.run_id] = hold
    early: DynamicHold = holds["early_run"]
    record: Callable[..., None] = early._record

    def record_then_rival_takes_over(
        *, connection: Any, events: tuple[DynamicPauseEvent, ...]
    ) -> None:
        record(connection=connection, events=events)
        holds["taker_run"].acquire(connection=connection, on_progress=None)

    recorders: dict[tuple[DynamicPauseEventType, ...], Callable[..., None]] = {
        (): record,
        (DynamicPauseEventType.PAUSED,): record_then_rival_takes_over,
        (DynamicPauseEventType.RESUMED,): record,
    }

    def record_or_take_over(*, connection: Any, events: tuple[DynamicPauseEvent, ...]) -> None:
        recorders[tuple(event.event_type for event in events)](connection=connection, events=events)

    early._record = record_or_take_over  # ty: ignore[invalid-assignment]

    with pytest.raises(AdapterUserError) as raised:
        early.acquire(connection=connection, on_progress=None)

    assert raised.value.code == test_case.expected_code
    assert test_case.expected_rival in str(raised.value)
    assert adapter.states == test_case.expected_states
    assert pause_events(connection=connection) == sorted(test_case.expected_events)
    holds["taker_run"].release(connection=connection)
