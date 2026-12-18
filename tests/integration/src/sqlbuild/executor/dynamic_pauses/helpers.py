"""A DuckDB adapter that tracks dynamic-table scheduling, and the plans the lease tests build."""

from __future__ import annotations

import time
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import CompiledRelationLocation, PlanOutput
from sqlbuild.adapter.contract.types import (
    DynamicListing,
    DynamicOperation,
    TablePromotionMode,
)
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.executor.build.classes.build_scheduler import BuildScheduler
from sqlbuild.executor.build.main._execute import execute_build_plan
from sqlbuild.executor.build.models import (
    BuildCallbacks,
    BuildExecutionResult,
    BuildRuntimeParams,
)
from sqlbuild.executor.dynamic_pauses._helpers.resume import run_dynamic_operation
from sqlbuild.executor.dynamic_pauses._helpers.sql import insert_sql, setup_statements
from sqlbuild.executor.dynamic_pauses.classes.dynamic_heartbeat import DynamicHeartbeat
from sqlbuild.executor.dynamic_pauses.classes.dynamic_hold import DynamicHold
from sqlbuild.executor.dynamic_pauses.constants import CLAIM_RUN_MARKER
from sqlbuild.executor.dynamic_pauses.main.hold_dynamic_models import hold_dynamic_models
from sqlbuild.executor.dynamic_pauses.main.resume_expired_holds import resume_expired_holds
from sqlbuild.executor.dynamic_pauses.models import DynamicPauseEvent
from sqlbuild.executor.dynamic_pauses.types import DynamicPauseEventType, StateLocation
from sqlbuild.runtime.execution_limits import constants as execution_limits_constants
from tests.integration.src.sqlbuild.compiler.planner.main._test_types import (
    BuildExecutionPlanTestCase,
)
from tests.integration.src.sqlbuild.compiler.planner.main.helpers import (
    build_execution_plan_from_kwargs,
    build_project_from_test_case,
)

type LeaseProject = BuildExecutionPlanTestCase


def lease_runtime(**fields: Any) -> BuildRuntimeParams:
    """Runtime settings that keep SQLBuild's own tables in `staging`, beside the models."""

    return BuildRuntimeParams(own_tables_location=(None, "staging"), **fields)


_DYNAMIC: dict[str, object] = {
    "materialized": "dynamic",
    "refresh": {"lag": "1h"},
    "refresh_warehouse": "transform_wh",
}
_CREATED_STATE: str = "ACTIVE"
TOTALS_QUERY: str = "SELECT count(*) AS orders FROM staging.orders"
_STATES: dict[DynamicOperation, str] = {
    DynamicOperation.SUSPEND: "SUSPENDED",
    DynamicOperation.RESUME: "ACTIVE",
}


class PausingDuckDbAdapter(DuckDbAdapter):
    """Builds dynamic models as tables and keeps their scheduling state as Snowflake would."""

    def __init__(self) -> None:
        super().__init__()
        self.states: dict[str, str] = {}
        self.operations: list[tuple[str, str]] = []

    def session_warehouse(self, *, connection: Any) -> str | None:
        del connection
        return "SESSION_WH"

    def dynamic_listing(
        self, *, connection: Any, database: str | None, schema: str | None, name: str
    ) -> DynamicListing | None:
        del connection, database, schema
        listings: dict[str, DynamicListing] = {
            listed: DynamicListing("1 hour", "TRANSFORM_WH", state)
            for listed, state in self.states.items()
        }
        return listings.get(name)

    def render_create_dynamic(
        self, *, destination: str, sql: str, target_lag: str, refresh_mode: str, warehouse: str
    ) -> tuple[str, ...]:
        del target_lag, refresh_mode, warehouse
        name: str = destination.rsplit(".", 1)[-1]
        self.states[name] = _CREATED_STATE
        self.operations.append(("create", name))
        return (f"CREATE OR REPLACE TABLE {destination} AS {sql}",)

    def render_dynamic_operation(
        self, *, destination: str, operation: DynamicOperation
    ) -> tuple[str, ...]:
        name: str = destination.rsplit(".", 1)[-1]
        self.states[name] = _STATES.get(operation, self.states[name])
        self.operations.append((operation.value, name))
        return ("SELECT 1",)


class SyncDuringTakeoverAdapter(PausingDuckDbAdapter):
    """Resumes models as a location sync would, right after `takeover_run` records its pause."""

    def __init__(self, *, takeover_run: str, resumed: dict[str, str]) -> None:
        super().__init__()
        self._takeover_run: str = takeover_run
        self._resumed: dict[str, str] = resumed

    def execute(self, *, connection: Any, sql: str) -> Any:
        cursor: Any = super().execute(connection=connection, sql=sql)
        recorded_takeover: bool = "'paused'" in sql and f"'{self._takeover_run}'" in sql
        self.states.update({True: self._resumed, False: {}}[recorded_takeover])
        return cursor


class ClaimHookAdapter(PausingDuckDbAdapter):
    """Runs one queued step after the next resume-claim write, and before or after the next read."""

    def __init__(self) -> None:
        super().__init__()
        self.after_claim_write: list[Callable[[Any], None]] = []
        self.before_claim_read: list[Callable[[Any], None]] = []
        self.after_claim_read: list[Callable[[Any], None]] = []
        self.after_holds_read: list[Callable[[Any], None]] = []
        self.claim_reads: int = 0

    def execute(self, *, connection: Any, sql: str) -> Any:
        cursor: Any = super().execute(connection=connection, sql=sql)
        wrote_claim: bool = sql.startswith("INSERT") and "'resuming'" in sql
        _run_next(
            steps={True: self.after_claim_write, False: []}[wrote_claim], connection=connection
        )
        return cursor

    def query(self, *, connection: Any, sql: str, limit: int | None) -> Any:
        read_claims: bool = "'resuming'" in sql
        _run_next(
            steps={True: self.before_claim_read, False: []}[read_claims], connection=connection
        )
        result: Any = super().query(connection=connection, sql=sql, limit=limit)
        read_holds: bool = "'paused'" in sql and not read_claims
        self.claim_reads += int(read_claims)
        _run_next(
            steps={True: self.after_claim_read, False: []}[read_claims], connection=connection
        )
        _run_next(steps={True: self.after_holds_read, False: []}[read_holds], connection=connection)
        return result


def _run_next(*, steps: list[Callable[[Any], None]], connection: Any) -> None:
    for step in [steps.pop(0) for _ in steps[:1]]:
        step(connection)


class RefusingResumeAdapter(PausingDuckDbAdapter):
    """Refuses to resume the models in `refused`, as a warehouse refusing the ALTER would."""

    def __init__(self, *, refused: frozenset[str]) -> None:
        super().__init__()
        self._refused: frozenset[str] = refused

    def render_dynamic_operation(
        self, *, destination: str, operation: DynamicOperation
    ) -> tuple[str, ...]:
        name: str = destination.rsplit(".", 1)[-1]
        refusing: bool = operation == DynamicOperation.RESUME and name in self._refused
        {True: _refuse_resume, False: _allow_operation}[refusing](name)
        return super().render_dynamic_operation(destination=destination, operation=operation)


def _refuse_resume(name: str) -> None:
    raise RuntimeError(f"insufficient privileges to resume {name}")


def _allow_operation(name: str) -> None:
    del name


class TokenPausingDuckDbAdapter(PausingDuckDbAdapter):
    """Also reads a table's change token, as Snowflake does without a running warehouse."""

    def read_relation_change_token(
        self, *, connection: Any, database: str | None, schema: str, name: str
    ) -> str | None:
        del database
        row: tuple[Any, ...] = connection.execute(
            f"SELECT COUNT(*) || '/' || COALESCE(CAST(MAX(recorded_at) AS VARCHAR), '') "
            f"FROM {schema}.{name}"
        ).fetchone()
        return str(row[0])


def lease_project_case(
    *,
    orders_query: str,
    report_locations: dict[str, str],
    refresh_on_build: bool,
    totals_query: str = TOTALS_QUERY,
) -> BuildExecutionPlanTestCase:
    """Orders, dynamic daily totals built from them, and any report table that reads those."""

    dynamic: dict[str, object] = {**_DYNAMIC, "refresh_on_build": refresh_on_build}
    return BuildExecutionPlanTestCase(
        description="orders and the daily totals built from them as a dynamic model",
        setup_sql=(),
        model_locations={"orders": "staging", "daily_totals": "staging", **report_locations},
        model_configs={
            "orders": {"materialized": "table"},
            "daily_totals": dynamic,
            "order_report": {"materialized": "table"},
        },
        model_queries={
            "orders": orders_query,
            "daily_totals": totals_query,
            "order_report": "SELECT orders FROM staging.daily_totals",
        },
        model_deps={"daily_totals": ("orders",), "order_report": ("daily_totals",)},
        full_refresh=False,
        expected_action={},
        expected_reason={},
    )


def plan_lease_project(
    *,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    case: BuildExecutionPlanTestCase,
    select: tuple[str, ...] = (),
) -> PlanOutput:
    """Plan the selected models against the warehouse as it stands."""

    return build_execution_plan_from_kwargs(
        project=build_project_from_test_case(case),
        adapter=adapter,
        connection=connection,
        select=select,
    )


def build_lease_project(
    *,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    case: BuildExecutionPlanTestCase,
    runtime: BuildRuntimeParams,
    database_path: Path,
    select: tuple[str, ...] = (),
    callbacks: BuildCallbacks | None = None,
) -> BuildExecutionResult:
    """Plan the selected models, then build them with `runtime` and `callbacks`."""

    return execute_build_plan(
        plan=plan_lease_project(adapter=adapter, connection=connection, case=case, select=select),
        adapter=adapter,
        connection_config={"database": str(database_path)},
        connections=(connection,),
        scheduler_connection=connection,
        runtime=replace(
            runtime,
            promotion_mode=TablePromotionMode(adapter.default_table_promotion_mode()),
        ),
        callbacks=callbacks,
    )


def dropping_scheduler_connection_after_nodes(*, monkeypatch: pytest.MonkeyPatch) -> None:
    """Close the scheduler connection once the nodes are built, as a dropped network path would,
    and check every connection before reuse so the build notices."""

    run: Callable[[BuildScheduler], Any] = BuildScheduler.run

    def run_then_drop(scheduler: BuildScheduler) -> Any:
        results: Any = run(scheduler)
        scheduler._scheduler_connection.current.close()
        return results

    monkeypatch.setattr(BuildScheduler, "run", run_then_drop)
    monkeypatch.setattr(execution_limits_constants, "IDLE_CONNECTION_PROBE_SECONDS", 0.0)


def heartbeat_count(*, connection: Any, run_id: str) -> int:
    """How many heartbeats the run `run_id` has recorded in the staging pause table."""

    rows: list[tuple[Any, ...]] = connection.execute(
        "SELECT count(*) FROM staging._sqlbuild_dynamic_pauses "
        "WHERE event_type = 'heartbeat' AND run_id = ?",
        [run_id],
    ).fetchall()
    return int(rows[0][0])


def pause_events(*, connection: Any) -> list[tuple[str, str, str, str]]:
    """Each recorded pause event's type, holding run, recording run and model, sorted."""

    rows: list[tuple[Any, ...]] = connection.execute(
        "SELECT event_type, run_id, recorded_by, relation_name "
        "FROM staging._sqlbuild_dynamic_pauses WHERE event_type NOT IN ('heartbeat', 'resuming') "
        f"AND run_id NOT LIKE '%{CLAIM_RUN_MARKER}%' ORDER BY 1, 2, 3, 4"
    ).fetchall()
    return [(str(row[0]), str(row[1]), str(row[2]), str(row[3])) for row in rows]


def recorded_events(*, connection: Any) -> list[tuple[str, str, str, str]]:
    """The recorded pause events, or none when no build created the pause table."""

    read: Callable[..., list[tuple[str, str, str, str]]] = {
        True: pause_events,
        False: lambda **_: [],
    }[bool(pause_table_names(connection=connection))]
    return read(connection=connection)


def pause_table_names(*, connection: Any) -> list[tuple[Any, ...]]:
    """The pause state table, when a build created one in staging."""

    return connection.execute(
        "SELECT table_name FROM information_schema.tables "
        "WHERE table_schema = 'staging' AND table_name = '_sqlbuild_dynamic_pauses'"
    ).fetchall()


def refuse_insert(*, connection: Any, events: tuple[DynamicPauseEvent, ...]) -> None:
    """Stand in for a pause-table insert the warehouse refuses."""

    del connection, events
    raise RuntimeError("pause table is read-only")


def seed_hold(
    *, adapter: PausingDuckDbAdapter, connection: Any, run_id: str, name: str, idle_seconds: int
) -> None:
    """A run's pause of `name`, with its last write `idle_seconds` ago, and the model suspended."""

    location: StateLocation = (None, "staging")
    connection.execute("CREATE SCHEMA IF NOT EXISTS staging")
    for statement in setup_statements(adapter=adapter, location=location):
        connection.execute(statement)
    relation: CompiledRelationLocation = CompiledRelationLocation(
        database=None, schema="staging", name=name, qualified_name=None
    )
    connection.execute(
        insert_sql(
            adapter=adapter,
            location=location,
            events=(
                DynamicPauseEvent(
                    event_type=DynamicPauseEventType.PAUSED,
                    run_id=run_id,
                    recorded_by=run_id,
                    relation=relation,
                ),
            ),
        )
    )
    connection.execute(
        "UPDATE staging._sqlbuild_dynamic_pauses "
        f"SET recorded_at = recorded_at - INTERVAL {idle_seconds} SECOND WHERE run_id = '{run_id}'"
    )
    adapter.states[name] = "SUSPENDED"


def held_by_dead_run(
    *, adapter: PausingDuckDbAdapter, connection: Any, database_path: Path
) -> PlanOutput:
    """Build once, then let `dead_run` pause `daily_totals` and stop; the plan a rebuild runs."""

    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query="SELECT 1 AS order_id", report_locations={}, refresh_on_build=False
        ),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query="SELECT 1 AS order_id UNION ALL SELECT 2",
            report_locations={},
            refresh_on_build=False,
        ),
    )
    dead: DynamicHold | None = hold_dynamic_models(
        plan=plan,
        adapter=adapter,
        runtime=lease_runtime(run_id="dead_run"),
        connection_config={"database": str(database_path)},
    )
    assert dead is not None
    dead.acquire(connection=connection, on_progress=None)
    return plan


def expired_hold_plan(
    *, adapter: PausingDuckDbAdapter, connection: Any, database_path: Path
) -> PlanOutput:
    """Build once, seed `dead_run`'s hold on `daily_totals` an hour silent; the rebuild's plan."""

    _ = build_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query="SELECT 1 AS order_id", report_locations={}, refresh_on_build=False
        ),
        runtime=lease_runtime(run_id="first_run"),
        database_path=database_path,
    )
    plan: PlanOutput = plan_lease_project(
        adapter=adapter,
        connection=connection,
        case=lease_project_case(
            orders_query="SELECT 1 AS order_id UNION ALL SELECT 2",
            report_locations={},
            refresh_on_build=False,
        ),
    )
    seed_hold(
        adapter=adapter,
        connection=connection,
        run_id="dead_run",
        name="daily_totals",
        idle_seconds=3600,
    )
    return plan


def age_beat_and_sync(
    *,
    adapter: PausingDuckDbAdapter,
    connection: Any,
    waiting: tuple[str, int],
    sync: tuple[str, float, str],
) -> None:
    """Age the waiting run as a long wait would, let it beat, run a sync, then close the claim."""

    run_id, age_seconds = waiting
    recorded_by, grace_seconds, claim_run = sync
    connection.execute(
        "UPDATE staging._sqlbuild_dynamic_pauses "
        f"SET recorded_at = recorded_at - INTERVAL {age_seconds} SECOND WHERE run_id = '{run_id}'"
    )
    aged: int = heartbeat_count(connection=connection, run_id=run_id)
    deadline: float = time.monotonic() + 2
    while heartbeat_count(connection=connection, run_id=run_id) <= aged and (
        time.monotonic() < deadline
    ):
        time.sleep(0.02)
    _ = resume_expired_holds(
        adapter=adapter,
        connection=connection,
        location=(None, "staging"),
        grace_seconds=grace_seconds,
        recorded_by=recorded_by,
        quiet_token=None,
    )
    connection.execute(
        insert_sql(
            adapter=adapter,
            location=(None, "staging"),
            events=(
                DynamicPauseEvent(
                    event_type=DynamicPauseEventType.RESUMED,
                    run_id=claim_run,
                    recorded_by=recorded_by,
                    relation=_daily_totals(),
                ),
            ),
        )
    )


def other_model_hold(*, adapter: PausingDuckDbAdapter, database_path: Path) -> DynamicHold:
    """`other_run`'s unacquired hold on `weekly_totals`, beside `daily_totals`' pause table."""

    return DynamicHold(
        adapter=adapter,
        held={
            "weekly_totals": CompiledRelationLocation(
                database=None, schema="staging", name="weekly_totals", qualified_name=None
            )
        },
        refreshed=frozenset(),
        state_location=(None, "staging"),
        settings=("other_run", False, 1800.0, False),
        heartbeat=lambda write: DynamicHeartbeat(
            adapter=adapter,
            connection_config={"database": str(database_path)},
            write=write,
            interval_seconds=60.0,
        ),
        claim_wait=(60.0, 0.01),
    )


def seed_claim(
    *, adapter: PausingDuckDbAdapter, connection: Any, claim_run: str, age_seconds: int
) -> None:
    """A sync's open claim on `daily_totals`, written `age_seconds` ago."""

    connection.execute(
        insert_sql(
            adapter=adapter,
            location=(None, "staging"),
            events=(
                DynamicPauseEvent(
                    event_type=DynamicPauseEventType.RESUMING,
                    run_id=claim_run,
                    recorded_by="location-sync:warehouse",
                    relation=_daily_totals(),
                ),
            ),
        )
    )
    connection.execute(
        "UPDATE staging._sqlbuild_dynamic_pauses "
        f"SET recorded_at = recorded_at - INTERVAL {age_seconds} SECOND "
        f"WHERE run_id = '{claim_run}'"
    )


def finish_claimed_resume(
    *, adapter: PausingDuckDbAdapter, connection: Any, claim_run: str
) -> None:
    """The claiming sync's next steps: resume daily_totals; close dead_run's hold and the claim."""

    run_dynamic_operation(
        adapter=adapter,
        connection=connection,
        relation=_daily_totals(),
        operation=DynamicOperation.RESUME,
    )
    connection.execute(
        insert_sql(
            adapter=adapter,
            location=(None, "staging"),
            events=tuple(
                DynamicPauseEvent(
                    event_type=DynamicPauseEventType.RESUMED,
                    run_id=run_id,
                    recorded_by="location-sync:warehouse",
                    relation=_daily_totals(),
                )
                for run_id in ("dead_run", claim_run)
            ),
        )
    )


def claim_events(*, connection: Any) -> list[tuple[str, str, str]]:
    """Each claim row's type, recording sync and model, sorted."""

    rows: list[tuple[Any, ...]] = connection.execute(
        "SELECT event_type, recorded_by, relation_name FROM staging._sqlbuild_dynamic_pauses "
        f"WHERE run_id LIKE '%{CLAIM_RUN_MARKER}%' ORDER BY 1, 2, 3"
    ).fetchall()
    return [(str(row[0]), str(row[1]), str(row[2])) for row in rows]


def _daily_totals() -> CompiledRelationLocation:
    return CompiledRelationLocation(
        database=None, schema="staging", name="daily_totals", qualified_name=None
    )


def pause_event_ids(*, connection: Any) -> list[tuple[str, str, str]]:
    """Each resume's event ID, holding run and recording run, sorted."""

    rows: list[tuple[Any, ...]] = connection.execute(
        "SELECT event_id, run_id, recorded_by FROM staging._sqlbuild_dynamic_pauses "
        f"WHERE event_type = 'resumed' AND run_id NOT LIKE '%{CLAIM_RUN_MARKER}%' "
        "ORDER BY 1, 2, 3"
    ).fetchall()
    return [(str(row[0]), str(row[1]), str(row[2])) for row in rows]
