"""`sqb build --changed` runs exactly what consumed changed inputs, across crashes and failures."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ChangedAuditEditE2ETestCase,
    ChangedBuildE2ETestCase,
    ChangedCrashE2ETestCase,
    ChangedFailedBuildE2ETestCase,
    ChangedFailedBuildOutcome,
    ChangedInFlightE2ETestCase,
    ChangedInFlightOutcome,
    ChangedReachE2ETestCase,
    ChangedReadSideE2ETestCase,
    ChangedTwoUpE2ETestCase,
    ChangedWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    CHANGED_ANY,
    CHANGED_BUILDS_AUDITS_FIXTURE,
    CHANGED_BUILDS_AUDITS_NO_ROWS_FIXTURE,
    CHANGED_BUILDS_FAILED_BUILD_FIXTURE,
    CHANGED_BUILDS_HELD_BACK_READ_SIDE_FIXTURE,
    CHANGED_BUILDS_REACH_FIXTURE,
    CHANGED_BUILDS_READ_SIDE_FIXTURE,
    CHANGED_BUILDS_TWO_UP_FIXTURE,
    CHANGED_BUILDS_UDF_FIXTURE,
    CHANGED_BUILDS_UNQUALIFIED_FIXTURE,
    DUCKDB_CHANGED,
    SQLITE_CHANGED,
    add_changed_overlay,
    apply_changed_step,
    changed_build_output,
    changed_build_steps,
    changed_failed_build_outcome,
    changed_in_flight_outcome,
    changed_plan_runs,
    kill_changed_build_mid_write,
    prepare_changed_project,
    run_changed_build,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

EVERY_MODEL: frozenset[str] = frozenset({"stg_orders", "stg_customers", "customer_orders"})
# Functions deploy on every build; `--changed` decides models and seeds only.
FUNCTIONS: frozenset[str] = frozenset(
    {
        "udf__order_key",
        "table_fn__customer_order_keys",
        "udf__raw_customer_count",
        "table_fn__raw_customers_from",
    }
)
# Their functions read raw.customers without declaring it, so they run on every build.
UNDECLARED_READERS: frozenset[str] = frozenset({"customers_via_table_fn", "customer_count_via_udf"})
EXPECTED_CHANGED_RUNS: tuple[tuple[str, frozenset[str]], ...] = (
    ("first --changed build", EVERY_MODEL),
    ("nothing changed", frozenset()),
    ("a new order", frozenset({"stg_orders", "customer_orders"})),
    ("a definition change", frozenset({"stg_customers", "customer_orders"})),
    ("a stale unselected upstream", frozenset({"customer_orders"})),
    ("the upstream is still stale", frozenset({"customer_orders"})),
    ("building the whole selection", frozenset({"stg_customers", "customer_orders"})),
    ("a plain build", EVERY_MODEL),
    ("after the plain build", frozenset()),
    ("full refresh", EVERY_MODEL),
)


_CUSTOMER_QUALITY: str = "python/nodes/audits/customer_quality.py"
_UNAUDITED_JOB: str = "staging_unaudited_job"
_REFUND_AUDIT: str = "sql/audits/generic/refund_below_limit.sql"


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description=warehouse.name, warehouse=warehouse, expected_ran=EXPECTED_CHANGED_RUNS
        )
        for warehouse in (DUCKDB_CHANGED, SQLITE_CHANGED)
    ],
    ids=lambda case: case.description,
)
def test_given_input_changes_when_building_with_changed_then_exactly_their_consumers_run(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    observed: list[tuple[str, frozenset[str]]] = []
    for step in changed_build_steps(test_case.warehouse):
        apply_changed_step(project_dir, test_case.warehouse, step)
        observed.append((step.description, run_changed_build(project_dir, step.arguments)))

    assert tuple(observed) == test_case.expected_ran


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description="duckdb",
            warehouse=DUCKDB_CHANGED,
            expected_ran=(
                (
                    "first --changed build",
                    EVERY_MODEL | UNDECLARED_READERS | {"first_customer_order_keys"},
                ),
                ("nothing changed", UNDECLARED_READERS),
                (
                    "a new order",
                    UNDECLARED_READERS
                    | {"stg_orders", "customer_orders", "first_customer_order_keys"},
                ),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_models_calling_functions_when_building_with_changed_then_only_changed_inputs_run(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_UDF_FIXTURE)
    observed: list[tuple[str, frozenset[str]]] = []
    for step in changed_build_steps(test_case.warehouse)[: len(test_case.expected_ran)]:
        apply_changed_step(project_dir, test_case.warehouse, step)
        ran: frozenset[str] = run_changed_build(project_dir, step.arguments)
        observed.append((step.description, ran - FUNCTIONS))
    warehouse_file: Path = project_dir / test_case.warehouse.warehouse_file
    test_case.warehouse.execute(
        warehouse_file, f"INSERT INTO {test_case.warehouse.customers_table} VALUES (2, 3)"
    )
    run_changed_build(project_dir, ("--changed",))
    function_reads: list[tuple[object, ...]] = test_case.warehouse.execute(
        warehouse_file,
        "SELECT (SELECT count(*) FROM main.customers_via_table_fn), "
        "(SELECT customer_count FROM main.customer_count_via_udf)",
    )

    assert tuple(observed) == test_case.expected_ran
    assert function_reads == [(2, 2)]


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedAuditEditE2ETestCase(
            description="a SQL generic audit's body",
            path="sql/audits/generic/order_below_limit.sql",
            old_text="> 1000",
            new_text="> 999",
            expected_ran=frozenset({"stg_orders"}),
        ),
        ChangedAuditEditE2ETestCase(
            description="a Python audit factory's case",
            path=_CUSTOMER_QUALITY,
            old_text="customer_id <=",
            new_text="customer_id <",
            expected_ran=frozenset({"stg_customers"}),
        ),
        ChangedAuditEditE2ETestCase(
            description="a helper the factory imports",
            path="python/nodes/shared/limits.py",
            old_text="= 1000",
            new_text="= 999",
            expected_ran=frozenset({"stg_customers"}),
        ),
        ChangedAuditEditE2ETestCase(
            description="the factory's docstring alone",
            path=_CUSTOMER_QUALITY,
            old_text="stay in the range",
            new_text="stay within the range",
            expected_ran=frozenset(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_edit_when_building_with_changed_then_its_model_reruns_for_its_checks(
    test_case: ChangedAuditEditE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=DUCKDB_CHANGED)
    add_changed_overlay(project_dir, CHANGED_BUILDS_AUDITS_FIXTURE)
    first: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    edited: Path = project_dir / test_case.path
    edited.write_text(
        edited.read_text(encoding="utf-8").replace(test_case.old_text, test_case.new_text),
        encoding="utf-8",
    )
    planned: dict[str, str] = changed_plan_runs(project_dir, ("--changed",))

    assert first == EVERY_MODEL
    assert planned == {name: "audits changed" for name in test_case.expected_ran}
    assert run_changed_build(project_dir, ("--changed",)) == test_case.expected_ran
    assert run_changed_build(project_dir, ("--changed",)) == frozenset()


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description="duckdb",
            warehouse=DUCKDB_CHANGED,
            expected_ran=(
                ("a build without audits", EVERY_MODEL),
                ("a changed build without audits", frozenset()),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_builds_without_audits_when_building_with_changed_then_audited_models_stay_skipped(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_AUDITS_FIXTURE)
    observed: tuple[tuple[str, frozenset[str]], ...] = (
        ("a build without audits", run_changed_build(project_dir, ("--no-audits",))),
        (
            "a changed build without audits",
            run_changed_build(project_dir, ("--changed", "--no-audits")),
        ),
    )

    assert observed == test_case.expected_ran


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description="duckdb",
            warehouse=DUCKDB_CHANGED,
            expected_ran=(
                ("the first build", EVERY_MODEL | {"stg_refunds"}),
                ("the audit edited", frozenset({"stg_refunds"})),
                ("after its checks ran", frozenset()),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_edit_on_a_model_without_input_rows_when_building_with_changed_then_its_checks_run_once(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    warehouse: ChangedWarehouse = test_case.warehouse
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=warehouse)
    warehouse.execute(
        project_dir / warehouse.warehouse_file,
        "CREATE TABLE raw.refunds (refund_id INTEGER, load_id INTEGER)",
    )
    add_changed_overlay(project_dir, CHANGED_BUILDS_AUDITS_NO_ROWS_FIXTURE)
    first: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    audit: Path = project_dir / _REFUND_AUDIT
    audit.write_text(audit.read_text(encoding="utf-8").replace("> 1000", "> 999"), encoding="utf-8")
    edited: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    observed: tuple[tuple[str, frozenset[str]], ...] = (
        ("the first build", first),
        ("the audit edited", edited),
        ("after its checks ran", run_changed_build(project_dir, ("--changed",))),
    )

    assert observed == test_case.expected_ran


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description="duckdb",
            warehouse=DUCKDB_CHANGED,
            expected_ran=(
                ("plan --changed", frozenset({"stg_customers", "stg_orders"})),
                ("plan of the job without audits", frozenset()),
                ("build of the job without audits", frozenset()),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_without_audits_when_planning_and_building_it_with_changed_then_both_agree(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_AUDITS_FIXTURE)
    run_changed_build(project_dir, ("--no-audits",))
    observed: tuple[tuple[str, frozenset[str]], ...] = (
        ("plan --changed", frozenset(changed_plan_runs(project_dir, ("--changed",)))),
        (
            "plan of the job without audits",
            frozenset(changed_plan_runs(project_dir, ("--select", _UNAUDITED_JOB))),
        ),
        (
            "build of the job without audits",
            run_changed_build(project_dir, ("--select", _UNAUDITED_JOB)),
        ),
    )

    assert observed == test_case.expected_ran


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildE2ETestCase(
            description="duckdb",
            warehouse=DUCKDB_CHANGED,
            expected_ran=(
                ("nothing changed", frozenset({"unqualified_customer_reader"})),
                ("customers redefined", frozenset({"customers", "unqualified_customer_reader"})),
                ("customers settled", frozenset({"unqualified_customer_reader"})),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_unqualified_name_matching_two_relations_when_building_with_changed_then_it_runs(
    test_case: ChangedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_UNQUALIFIED_FIXTURE)
    customers_model: Path = project_dir / "sql/models/customers.sql"
    run_changed_build(project_dir, ("--select", "+customers"))
    run_changed_build(project_dir, ("--changed",))
    nothing_changed: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    customers_model.write_text(
        customers_model.read_text(encoding="utf-8").replace(
            '__ref("stg_customers")', '__ref("stg_customers") WHERE customer_id > 100'
        ),
        encoding="utf-8",
    )
    redefined: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    # Nothing orders the reader after the undeclared `customers`, so it may read it before the
    # rebuild; it runs on every `--changed` build, so the next one reads the settled model.
    settled: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    modelled: list[tuple[object, ...]] = test_case.warehouse.execute(
        project_dir / test_case.warehouse.warehouse_file,
        "SELECT modelled FROM main.unqualified_customer_reader",
    )

    assert (
        ("nothing changed", nothing_changed),
        ("customers redefined", redefined),
        ("customers settled", settled),
    ) == test_case.expected_ran
    assert modelled == [(0,)]


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedCrashE2ETestCase(
            description=warehouse.name,
            warehouse=warehouse,
            expected_ran=EVERY_MODEL,
            expected_killed_rows=[("order_weights", "started")],
        )
        for warehouse in (DUCKDB_CHANGED, SQLITE_CHANGED)
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_killed_mid_write_when_building_with_changed_then_every_interrupted_model_runs(
    test_case: ChangedCrashE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    first: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    settled: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    finished, killed_rows = kill_changed_build_mid_write(project_dir, test_case.warehouse)

    assert (first, settled) == (test_case.expected_ran, frozenset())
    assert "stg_orders" in finished
    assert killed_rows == test_case.expected_killed_rows
    assert run_changed_build(project_dir, ("--changed",)) == test_case.expected_ran
    assert run_changed_build(project_dir, ("--changed",)) == frozenset()


ORDER_LOG_MODELS: frozenset[str] = frozenset({"order_log", "order_log_totals"})


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedFailedBuildE2ETestCase(
            description=f"{DUCKDB_CHANGED.name}, repaired with --changed",
            warehouse=DUCKDB_CHANGED,
            repair_arguments=("--changed",),
            expected_outcome=ChangedFailedBuildOutcome(
                failed=(1, frozenset()),
                repaired=(0, ORDER_LOG_MODELS),
                again=(0, frozenset()),
                appended_rows=(2, 2),
                phases={
                    "order_log": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                    "order_log_totals": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                },
            ),
        ),
        ChangedFailedBuildE2ETestCase(
            description=f"{DUCKDB_CHANGED.name}, repaired with a plain build",
            warehouse=DUCKDB_CHANGED,
            repair_arguments=(),
            expected_outcome=ChangedFailedBuildOutcome(
                failed=(1, frozenset()),
                repaired=(0, EVERY_MODEL | ORDER_LOG_MODELS),
                again=(0, frozenset()),
                appended_rows=(2, 2),
                phases={
                    "order_log": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                    "order_log_totals": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                },
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_build_when_changed_builds_follow_within_the_skew_then_nothing_runs_twice(
    test_case: ChangedFailedBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_FAILED_BUILD_FIXTURE)

    assert run_changed_build(project_dir, ()) == EVERY_MODEL | ORDER_LOG_MODELS
    assert (
        changed_failed_build_outcome(project_dir, test_case.warehouse, test_case.repair_arguments)
        == test_case.expected_outcome
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedInFlightE2ETestCase(
            description=DUCKDB_CHANGED.name,
            warehouse=DUCKDB_CHANGED,
            expected_outcome=ChangedInFlightOutcome(
                killed=["started", "started", "succeeded"],
                ran=ORDER_LOG_MODELS,
                phases=["started", "started", "started", "succeeded", "succeeded"],
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_that_never_recorded_its_end_when_building_with_changed_then_its_execution_stays_unfinished(
    test_case: ChangedInFlightE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_FAILED_BUILD_FIXTURE)

    assert run_changed_build(project_dir, ()) == EVERY_MODEL | ORDER_LOG_MODELS
    assert changed_in_flight_outcome(project_dir, test_case.warehouse) == test_case.expected_outcome


REACH_MODELS: frozenset[str] = EVERY_MODEL | {
    "int_orders",
    "fct_revenue",
    "rpt_pnl",
    "orders_export",
    "summary",
}
STG_ORDERS_REDEFINED: str = (
    'MODEL (description "Staged orders.", materialized table);\n'
    'SELECT order_id, customer_id FROM __source("raw_orders") WHERE order_id > 0\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedReachE2ETestCase(
            description=DUCKDB_CHANGED.name,
            warehouse=DUCKDB_CHANGED,
            expected_redefined=frozenset(
                {"stg_orders", "int_orders", "orders_export", "customer_orders"}
            ),
            expected_summary="Changed: 4 of 8 selected models and seeds run; "
            "1 unchanged and 3 held back",
            expected_plan_lines=(
                "Counting: definition (source data not counted) · reach: job",
                "Changed (1)",
                "Downstream of changes (3)",
                "Held back (3)",
                "job finance_daily_job",
                "reads fct_revenue, which is held back",
            ),
            expected_job_run=frozenset({"fct_revenue", "rpt_pnl"}),
            expected_reach_all=frozenset({"summary"}),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_scheduled_jobs_when_building_with_changed_then_a_change_stops_at_another_jobs_edge(
    test_case: ChangedReachE2ETestCase, tmp_path: Path
) -> None:
    warehouse: ChangedWarehouse = test_case.warehouse
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_REACH_FIXTURE)
    first: frozenset[str] = run_changed_build(project_dir, (CHANGED_ANY,))
    warehouse.execute(
        project_dir / warehouse.warehouse_file, "INSERT INTO raw.orders VALUES (2, 1, 2)"
    )
    new_data: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    (project_dir / "sql/models/stg_orders.sql").write_text(STG_ORDERS_REDEFINED, encoding="utf-8")
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--changed"), project_dir=project_dir
    )
    redefined, build_output = changed_build_output(project_dir, ("--changed",))
    held: frozenset[str] = run_changed_build(project_dir, ("--changed",))
    job_run: frozenset[str] = run_changed_build(
        project_dir, ("--changed", "--select", "finance_daily_job")
    )
    reach_all: frozenset[str] = run_changed_build(project_dir, ("--changed", "--reach", "all"))
    refused: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--reach", "all"), project_dir=project_dir
    )

    assert first == REACH_MODELS
    assert new_data == frozenset(), "new source data is not a change by default"
    assert redefined == test_case.expected_redefined, (
        "the change stops at finance_daily_job; a job without a trigger and a model in no job run"
    )
    assert test_case.expected_summary in build_output
    assert plan.returncode == 0, plan.stdout + plan.stderr
    for line in test_case.expected_plan_lines:
        assert line in plan.stdout, plan.stdout
    assert held == frozenset(), "held-back models wait for their job, not the next --changed"
    assert job_run == test_case.expected_job_run, "running a job never holds back its own models"
    assert reach_all == test_case.expected_reach_all
    assert refused.returncode != 0
    assert "--reach needs --changed" in refused.stdout + refused.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedTwoUpE2ETestCase(
            description=DUCKDB_CHANGED.name,
            warehouse=DUCKDB_CHANGED,
            expected_crm_run=frozenset({"stg_customers", "customer_orders"}),
            expected_downstream=frozenset({"customer_sales"}),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_two_jobs_each_holding_a_redefined_upstream_when_building_changed_then_a_model_two_levels_down_runs(
    test_case: ChangedTwoUpE2ETestCase, tmp_path: Path
) -> None:
    warehouse: ChangedWarehouse = test_case.warehouse
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=warehouse)
    add_changed_overlay(project_dir, CHANGED_BUILDS_TWO_UP_FIXTURE)
    first: frozenset[str] = run_changed_build(project_dir, (CHANGED_ANY,))
    (project_dir / "sql/models/stg_orders.sql").write_text(STG_ORDERS_REDEFINED, encoding="utf-8")
    (project_dir / "sql/models/stg_customers.sql").write_text(
        'MODEL (description "Staged customers.", materialized table);\n'
        'SELECT customer_id FROM __source("raw_customers") WHERE customer_id > 0\n',
        encoding="utf-8",
    )
    sales_staged: frozenset[str] = run_changed_build(
        project_dir, ("--changed", "--select", "stg_orders")
    )
    crm_run: frozenset[str] = run_changed_build(
        project_dir, ("--changed", "--select", "crm_daily_job")
    )
    downstream: frozenset[str] = run_changed_build(project_dir, ("--changed",))

    assert first == {"stg_customers", "stg_orders", "customer_orders", "customer_sales"}
    assert sales_staged == {"stg_orders"}
    assert crm_run == test_case.expected_crm_run
    assert downstream == test_case.expected_downstream, (
        "sales_daily_job holds the stg_orders change that reached customer_orders, so customer_sales "
        "runs even though crm_daily_job holds the stg_customers change too"
    )


STG_CUSTOMERS_REDEFINED: str = (
    'MODEL (description "Staged customers.", materialized table);\n'
    'SELECT customer_id FROM __source("raw_customers") WHERE customer_id > 0\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedReadSideE2ETestCase(
            description="an asset reading an unchanged model and a changed one",
            warehouse=DUCKDB_CHANGED,
            overlays=(CHANGED_BUILDS_READ_SIDE_FIXTURE,),
            redefined_model="stg_customers",
            redefinition=STG_CUSTOMERS_REDEFINED,
            expected_ran=frozenset({"stg_customers", "customer_orders"}),
            expected_calls=("order_book", "source_book"),
            expected_assets=(("order_book", "success", None), ("source_book", "success", None)),
            expected_checks=(),
            expected_control_calls=("order_book", "source_book"),
        ),
        ChangedReadSideE2ETestCase(
            description="an asset reading only a model held back for its job",
            warehouse=DUCKDB_CHANGED,
            overlays=(
                CHANGED_BUILDS_REACH_FIXTURE,
                CHANGED_BUILDS_READ_SIDE_FIXTURE,
                CHANGED_BUILDS_HELD_BACK_READ_SIDE_FIXTURE,
            ),
            redefined_model="stg_orders",
            redefinition=STG_ORDERS_REDEFINED,
            expected_ran=frozenset(
                {"stg_orders", "int_orders", "orders_export", "customer_orders"}
            ),
            expected_calls=("order_book",),
            expected_assets=(
                ("order_book", "success", None),
                ("revenue_book", "skipped", "soft"),
                ("source_book", "skipped", "soft"),
            ),
            expected_checks=(("revenue_book_present", "skipped"),),
            expected_control_calls=(
                "order_book",
                "revenue_book",
                "revenue_book_present",
                "source_book",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_read_side_asset_over_models_changed_leaves_alone_when_building_with_changed_then_it_runs_once_or_keeps_its_output(
    test_case: ChangedReadSideE2ETestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls_file: Path = tmp_path / "calls.txt"
    monkeypatch.setenv("CALLS_FILE", str(calls_file))
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=test_case.warehouse)
    overlay: Path
    for overlay in test_case.overlays:
        add_changed_overlay(project_dir, overlay)
    run_changed_build(project_dir, (CHANGED_ANY,))
    calls_file.write_text("", encoding="utf-8")
    (project_dir / f"sql/models/{test_case.redefined_model}.sql").write_text(
        test_case.redefinition, encoding="utf-8"
    )
    json_output: Path = tmp_path / "changed.json"
    ran, output = changed_build_output(
        project_dir, ("--changed", "--json-output", str(json_output))
    )
    changed_calls: list[str] = sorted(calls_file.read_text(encoding="utf-8").split())
    calls_file.write_text("", encoding="utf-8")
    run_changed_build(project_dir, ())
    document: dict[str, Any] = json.loads(json_output.read_text(encoding="utf-8"))
    outcomes: dict[str, tuple[str, str | None]] = {
        asset["name"]: (asset["status"], asset.get("skip_mode")) for asset in document["assets"]
    }
    assets: tuple[tuple[str, str, str | None], ...] = tuple(
        (name, *outcomes[name]) for name, _, _ in test_case.expected_assets
    )
    check_statuses: dict[str, str] = {
        check["name"]: check["status"] for check in document["checks"]
    }
    checks: tuple[tuple[str, str], ...] = tuple(
        (name, check_statuses[name]) for name, _ in test_case.expected_checks
    )

    assert ran == test_case.expected_ran
    assert tuple(changed_calls) == test_case.expected_calls, output
    assert (document["status"], assets) == ("success", test_case.expected_assets), (
        "a passing build holds back a selected asset only where --changed keeps its output"
    )
    skipped_checks: set[str] = set(
        re.findall(r"^\s*check\s+(\S+)\s+SKIP\s+upstream ", output, re.MULTILINE)
    )
    assert (checks, sorted(skipped_checks), document["summary"]["nodes"]["skip_count"]) == (
        test_case.expected_checks,
        sorted(name for name, _ in test_case.expected_checks),
        sum(status == "skipped" for _, status, _ in test_case.expected_assets)
        + len(test_case.expected_checks),
    ), "a check on a kept asset is skipped with it, not counted as a warning or a failure"
    assert (
        tuple(sorted(calls_file.read_text(encoding="utf-8").split()))
        == test_case.expected_control_calls
    ), "without --changed, every asset runs"
