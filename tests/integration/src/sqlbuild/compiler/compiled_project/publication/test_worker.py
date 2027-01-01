"""Retained compiler baselines cross the native worker boundary before lifecycle writes."""

import json
import os
import re
import signal
import sqlite3
import subprocess
import sys
import time
from dataclasses import replace
from datetime import datetime
from itertools import product
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen
from uuid import uuid4

import duckdb
import pytest

from sqlbuild._native import (
    DiscoveredProjectInputs,
    NativeOrchestrationSnapshot,
    build_compiled_project,
    build_orchestration_snapshot,
    discover_project_inputs,
)
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.compiler.compile.types import CompiledProjectView
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import (
    METADATA,
    TYPE_PROOF_FILES,
    duckshop_orchestration,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    BlockedMemberTestCase,
    BlockedProducerLoadTestCase,
    BuiltBeforeTestCase,
    CancelRetryTestCase,
    CheckExecutionTestCase,
    CheckResultsTestCase,
    ClaimedLoadTestCase,
    ClaimedWorker,
    FailedNodeReasonTestCase,
    ForcedWorkerStopTestCase,
    GroupExecutionTestCase,
    HeldBackMemberTestCase,
    HeldNodeRunTestCase,
    IntendedSkipGroupTestCase,
    MemberCancelTestCase,
    MemberRetryFunctionTestCase,
    NamedJobsSinkTestCase,
    NodeResultsTestCase,
    NodeWarningsTestCase,
    ProviderSecretsHealthTestCase,
    PublishedSinkTestCase,
    RetainedBaselineTestCase,
    SelfSkippingRetryTestCase,
    SiblingAssetLoadTestCase,
    SkipDecisionTestCase,
    SnapshotWorkerTestCase,
    UnclaimedLoadTestCase,
    WorkerExecutionTestCase,
    WorkerHangUpTestCase,
    WorkerReportTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    BLOCKED_GROUP_WAREHOUSE,
    CANCEL_WITH_FAILED_REFUNDS,
    CANCELLED_MEMBER,
    INGRESS_LOADER_FILES,
    INTERMEDIATE_LOADER_FILES,
    LOADED_ORDER_FILES,
    MARTS_CANCEL,
    MEMBER_CANCEL_OUTCOMES,
    MEMBER_CANCEL_REASON,
    ORDER_THROUGH_VIEW_FILES,
    REGION_PROVIDER_FILES,
    SKIP_DECISION_SELECTION,
    STAGING_CANCEL,
    awaits_grant,
    bearer_headers,
    blocked_group_files,
    blocked_member_group,
    blocked_sensor_files,
    cancel_member,
    cancel_running_statement,
    claimed_worker,
    control_database,
    control_query,
    current_snapshot,
    duckdb_rows,
    group_against_one_build,
    hold_write_lock,
    intended_skip_group_files,
    launch_adhoc,
    loader_member_outcome,
    member_attempts,
    member_cancel_group,
    member_cancel_group_reason,
    member_cancel_record,
    member_cancel_response,
    member_outcomes,
    member_retry_function_files,
    open_gate,
    processes_naming,
    provider_secrets_health,
    publish_generation,
    recalled_skip_causes,
    report_totals_files,
    report_worker_change,
    request_adhoc,
    restarted_scheduler,
    retry_cancelled_member,
    retry_group_member,
    round_trip_loader_files,
    run_and_node_status,
    run_event_times,
    run_failure_alerts,
    run_write_set,
    running_statement,
    scheduled_worker,
    selected_nodes,
    sensor_requests,
    skip_decision_files,
    skipped_member_reasons,
    snapshot_api,
    started_and_frozen_functions,
    uncooperative_worker_pid,
    version_skip_alerts,
    wait_for_log,
    wait_for_run,
    wait_for_sensor_past,
    wait_for_sensor_requests,
    wait_until_gate_read,
    without_loads,
    worker_printed,
    worker_result,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

ENV_FILE_REGION_FILES: dict[str, str] = {
    ".env": "WORKER_ENV_REGION_CODE=42\nWORKER_ENV_TOKEN=worker-token\n"
} | REGION_PROVIDER_FILES

# The status reason of a worker run that ended as its nodes did.
# Fails broken_orders' build with an OSError, as a dropped warehouse connection would.
_BROKEN_ORDERS_CONNECTION_RESET: str = """
import sqlbuild.executor.build.classes.build_scheduler as scheduler

_dispatch = scheduler._dispatch_model


def _dispatch_model(**arguments):
    if arguments["context"].entry.name == "broken_orders":
        raise OSError("connection reset by peer")
    return _dispatch(**arguments)


scheduler._dispatch_model = _dispatch_model
"""
_COMPLETED: str = "run process executor completed and closed its connections"
# The loader's skip in marts_job over the relay staging_job kept: what it read, and where the skip began.
_RELAYED_EXPORT_SKIP: tuple[object, object] = (
    "asset:relay_export",
    {"node_key": "asset:export_orders", "kind": "skipped", "job_key": "staging_job"},
)
# The loader's skip in marts_job when staging_job's export_orders failed or skipped itself.
_FAILED_EXPORT_SKIP: tuple[object, object] = (
    "asset:export_orders",
    {"node_key": "asset:export_orders", "kind": "failure", "job_key": "staging_job"},
)
_SELF_SKIPPED_EXPORT_SKIP: tuple[object, object] = (
    "asset:export_orders",
    {"node_key": "asset:export_orders", "kind": "skipped", "job_key": "staging_job"},
)

# marts_job builds only what staging_job's failure skips, and gate_job reads none of it.
NOTHING_OF_ITS_OWN_FILES: dict[str, str] = {
    "orchestration/jobs/marts_job.toml": (
        'name = "marts_job"\ndescription = "Build marts."\nselect = "totals"\n'
    ),
    "sql/models/gate_orders.sql": (
        "MODEL (description 'Gated orders.', materialized table);\nSELECT 1 AS amount\n"
    ),
}

# marts_job also posts to a ledger whose provider fails to close once the job's nodes ran.
FAILING_TEARDOWN_FILES: dict[str, str] = {
    "python/providers/ledger.py": (
        "from sqlbuild.providers import Provider\n\n\n"
        "class Ledger(Provider):\n"
        '    """The order ledger connection."""\n\n'
        "    def teardown(self):\n"
        "        raise RuntimeError('the ledger connection did not close')\n"
    ),
    "python/nodes/assets/ledger_orders/asset.py": (
        "from python.providers.ledger import Ledger\n"
        "from sqlbuild.assets import asset\n\n\n"
        "@asset(description='Posts orders to the ledger.')\n"
        "def ledger_orders(ctx, ledger: Ledger):\n"
        "    return None\n"
    ),
    "orchestration/jobs/marts_job.toml": (
        'name = "marts_job"\ndescription = "Build marts."\nselect = "orders totals ledger_orders"\n'
    ),
}

# The command failure names the error, not only where to find it.
_LEDGER_CLOSE_FAILED: str = (
    "The command failed: ProviderTeardownError: Provider 'ledger' (Ledger) failed during "
    "teardown: the ledger connection did not close"
)


# When each skip-decision case runs, and the SQL that sets the warehouse up for it.
_TABLES_EXIST: tuple[str, tuple[str, ...]] = (
    "the loaded tables exist",
    (
        "CREATE TABLE raw_fan AS SELECT 0 AS row_id",
        "CREATE TABLE raw_chain AS SELECT 0 AS row_id",
    ),
)
_FIRST_RUN: tuple[str, tuple[str, ...]] = ("a first run", ())
_VIEW_EXISTS: tuple[str, tuple[str, ...]] = (
    "the view already exists",
    (*_TABLES_EXIST[1], "CREATE VIEW chain_view AS SELECT row_id FROM raw_chain"),
)
_PRESENT_FAILS: tuple[str, tuple[str, ...]] = ("the present feed fails", _TABLES_EXIST[1])
_ORDERS: str = "CREATE TABLE raw_orders AS SELECT 1 AS order_id"
_ORDERS_AND_TABLES_EXIST: tuple[str, tuple[str, ...]] = (
    "the loaded tables exist",
    (*_TABLES_EXIST[1], _ORDERS),
)
# A round-trip chain's first run: the source it reads is there, the tables it loads are not.
_ORDERS_ONLY: tuple[str, tuple[str, ...]] = ("the loaded tables are missing", (_ORDERS,))
# The unmanaged source a round-trip chain reads.
_CHAIN_READS_ORDERS: tuple[str, ...] = ("raw_orders",)

# The nodes that run when only the absent feed skips, in one build as in the group.
SKIP_DECISION_RAN: frozenset[str] = frozenset(
    {
        "asset:feed_present",
        "asset:feed_fan_in",
        "source:raw_fan",
        "model:fan_view",
        "asset:rounds_fan",
        "source:raw_rounds",
        "asset:report_rounds",
    }
)
# How the group, its members and the nodes that run end: everything succeeds around the skip.
_ALL_SUCCEED: tuple[str, dict[str, str], frozenset[str]] = (
    "success",
    dict.fromkeys(("feeds_job", "rounds_job", "reports_job"), "success"),
    SKIP_DECISION_RAN,
)
# The chain's loader soft-skips while its table is there, so what reads the table runs on it.
_CHAIN_RUNS: tuple[str, dict[str, str], frozenset[str]] = (
    "success",
    _ALL_SUCCEED[1],
    SKIP_DECISION_RAN
    | {
        "model:chain_view",
        "asset:rounds_chain",
        "asset:rounds_both",
        "model:chain_report",
    },
)
# A hard skip holds back everything behind the absent feed, whether or not the tables are there.
_HARD_SKIPS: tuple[str, dict[str, str], frozenset[str]] = (
    "success",
    _ALL_SUCCEED[1],
    frozenset({"asset:feed_present"}),
)
# A failed feed fails its member and blocks the members that read it, while the chain behind the
# soft-skipped feed still reads its standing table.
_FEED_FAILS: tuple[str, dict[str, str], frozenset[str]] = (
    "failed",
    {"feeds_job": "failed", "rounds_job": "blocked", "reports_job": "blocked"},
    frozenset({"model:chain_view", "asset:rounds_chain", "model:chain_report"}),
)


@pytest.mark.parametrize(
    "test_case",
    [
        GroupExecutionTestCase(
            "group execution preserves independent downstream work",
            "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS INTEGER) AS amount FROM source",
            "SELECT amount FROM orders",
            "failed",
            [(11,)],
            expected_child_statuses={"staging_job": ("failed",), "marts_job": ("blocked",)},
        ),
        GroupExecutionTestCase(
            "successful jobs honor compiled boundaries",
            "SELECT 17 AS amount",
            "SELECT amount FROM totals",
            "success",
            [(17,)],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("success",)},
            expected_totals=("success", None),
            expected_staging_reason=_COMPLETED,
        ),
        GroupExecutionTestCase(
            "a member whose build is only a new asset that skips itself succeeds",
            "SELECT 17 AS amount",
            "SELECT amount FROM broken_orders",
            "success",
            [(17,)],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("success",)},
            expected_staging_reason=_COMPLETED,
            files={
                "python/nodes/assets/export_totals/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/self_skipping_export.py"
                ).read_text(),
                "orchestration/jobs/marts_job.toml": (
                    'name = "marts_job"\ndescription = "Build marts."\nselect = "export_totals"\n'
                ),
            },
            expected_totals=None,
        ),
        GroupExecutionTestCase(
            "a member whose warning audit fails completes with warnings and succeeds",
            "SELECT 17 AS amount",
            "SELECT amount FROM totals",
            "success",
            [(17,)],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("success",)},
            expected_totals=("success", None),
            expected_staging_reason=_COMPLETED,
            files={
                "sql/models/totals.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/warned_totals.sql"
                ).read_text(),
            },
        ),
        GroupExecutionTestCase(
            "a member whose audit has too few rows to judge completes and succeeds",
            "SELECT 17 AS amount",
            "SELECT amount FROM totals",
            "success",
            [],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("success",)},
            expected_totals=("success", None),
            expected_staging_reason=_COMPLETED,
            files={
                "sql/models/totals.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/unjudged_totals.sql"
                ).read_text(),
                "sql/audits/generic/positive_amount_rate.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/positive_amount_rate.sql"
                ).read_text(),
            },
        ),
        GroupExecutionTestCase(
            "a member whose build succeeds, warns and skips itself ends warn",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "warn",
            [(11,)],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("warn",)},
            expected_totals=None,
            expected_staging_reason=_COMPLETED,
            files={
                "python/nodes/assets/export_staged/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/warned_export.py"
                ).read_text(),
                "python/nodes/assets/export_totals/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/self_skipping_export.py"
                ).read_text(),
                "orchestration/jobs/marts_job.toml": (
                    'name = "marts_job"\ndescription = "Build marts."\n'
                    'select = "orders export_staged export_totals"\n'
                ),
            },
        ),
        GroupExecutionTestCase(
            "a member whose asset warns ends warn",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "warn",
            [(11,)],
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("warn",)},
            expected_totals=None,
            expected_staging_reason=_COMPLETED,
            files={
                "python/nodes/assets/export_staged/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/warned_export.py"
                ).read_text(),
                "orchestration/jobs/marts_job.toml": (
                    'name = "marts_job"\ndescription = "Build marts."\nselect = "orders export_staged"\n'
                ),
            },
        ),
        GroupExecutionTestCase(
            "a platform sensor starts group parents and children",
            "SELECT 17 AS amount",
            "SELECT amount FROM totals",
            "success",
            [(17,)],
            expected_origin="sensor",
            expected_child_statuses={"staging_job": ("success",), "marts_job": ("success",)},
            expected_totals=("success", None),
            expected_staging_reason=_COMPLETED,
            files={
                "orchestration/job_groups/annual_orders_job_group.toml": (
                    'name = "annual_orders_job_group"\n'
                    'description = "Stage then build marts."\n'
                    'jobs = ["marts_job", "staging_job"]\n'
                ),
                "orchestration/sensors/health_orders_sensor.py": (
                    "from sqlbuild.orchestration import PlatformEventKind, RunRequest, platform_event, sensor\n"
                    "@sensor(description='Refresh on platform heartbeat.', "
                    "when=platform_event(kinds=[PlatformEventKind.HEARTBEAT]), minimum_interval_seconds=60)\n"
                    "def health_orders_sensor(ctx):\n"
                    "    return RunRequest(job='annual_orders_job_group', run_key='annual')\n"
                ),
            },
        ),
        GroupExecutionTestCase(
            "a member whose model an unselected failed load holds back blocks the next, naming the load",
            'SELECT CAST(order_id AS BIGINT) AS amount FROM __source("raw_orders")',
            "SELECT amount FROM broken_orders",
            "failed",
            [(99,)],
            expected_child_statuses={"staging_job": ("failed",), "marts_job": ("blocked",)},
            expected_totals=("skipped", "source:raw_orders"),
            expected_staging_reason="model:broken_orders was blocked by source:raw_orders",
            expected_broken_orders="skipped",
            files={
                "python/nodes/loads/raw_orders/loader.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/failing_orders_loader.py"
                ).read_text(),
                "sql/sources/raw_orders.yml": (
                    "sources:\n  - name: raw_orders\n    description: Partner orders.\n"
                    "    managed: true\n    table: raw_orders\n    columns:\n"
                    "      - name: order_id\n        type: BIGINT\n"
                ),
            },
        ),
        GroupExecutionTestCase(
            "an OSError inside one member's node fails that node; its member's other nodes run",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "failed",
            [(11,)],
            expected_child_statuses={"staging_job": ("failed",), "marts_job": ("blocked",)},
            sitecustomize=_BROKEN_ORDERS_CONNECTION_RESET,
            expected_staging_nodes=[
                (
                    "model:broken_orders",
                    "failed",
                    "execute",
                    "OSError: connection reset by peer",
                ),
                ("model:stg_orders", "success", None, None),
            ],
        ),
        GroupExecutionTestCase(
            "a failed critical node stops nothing beyond the default policy",
            "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS INTEGER) AS amount FROM source",
            "SELECT amount FROM orders",
            "failed",
            [(11,)],
            expected_child_statuses={"staging_job": ("failed",), "marts_job": ("blocked",)},
            files={
                "sql/models/broken_orders.sql": (
                    "MODEL (description 'Critical orders.', materialized table, critical true);\n"
                    "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS INTEGER) AS amount FROM source\n"
                ),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_scheduled_group_when_workers_execute_then_dependencies_and_failure_policy_hold(
    test_case: GroupExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project_dir: Path = tmp_path / "project"
    project_dir.mkdir(parents=True)
    with duckdb.connect(str(project_dir / "warehouse.duckdb")) as warehouse:
        warehouse.execute("CREATE TABLE broken_orders AS SELECT 99 AS amount")
    test_case = replace(
        test_case,
        files={
            "sql/models/orders.sql": (
                "MODEL (description 'Independent orders.', materialized table);\n"
                'SELECT amount FROM __ref("stg_orders")\n'
            ),
            "sql/models/stg_orders.sql": (
                "MODEL (description 'Staged orders.', materialized table);\nSELECT 11 AS amount\n"
            ),
            "sql/models/broken_orders.sql": (
                "MODEL (description 'Source values.', materialized table);\n" + test_case.model_sql
            ),
            "sql/models/totals.sql": (
                "MODEL (description 'Dependent totals.', materialized table);\n"
                'SELECT amount FROM __ref("broken_orders")\n'
            ),
            "orchestration/jobs/staging_job.toml": (
                'name = "staging_job"\n'
                'description = "Stage orders."\n'
                'select = "stg_orders broken_orders"\n'
            ),
            "orchestration/jobs/marts_job.toml": (
                'name = "marts_job"\n'
                'description = "Build independent marts."\n'
                'select = "orders totals"\n'
            ),
            "orchestration/job_groups/annual_orders_job_group.toml": (
                'name = "annual_orders_job_group"\n'
                'description = "Stage then build marts."\n'
                'jobs = ["marts_job", "staging_job"]\n'
                'schedule = { cron = "0 0 * * *", timezone = "UTC", starts_at = "2000-01-01T00:00:00Z" }\n'
            ),
        }
        | test_case.files,
        default_job_files={},
    )
    extlib: Path = tmp_path / "extlib"
    extlib.mkdir()
    _ = (extlib / "sitecustomize.py").write_text(test_case.sitecustomize)
    monkeypatch.setenv(
        "PYTHONPATH", os.pathsep.join(filter(None, (str(extlib), os.environ.get("PYTHONPATH"))))
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        parent: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        assert parent["status"] == test_case.expected_status, worker.log.read_text()
        request: Request = Request(
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs",
            headers={**bearer_headers(worker.api.bearer)},
        )
        # A run another schedule tick queues, such as at midnight UTC, is not this group's.
        with urlopen(request, timeout=5) as response:
            runs: dict[str, Any] = {
                run["job_key"]: run
                for run in filter(
                    lambda run: run["root_run_id"] == parent["run_id"],
                    json.load(response)["runs"],
                )
            }
        assert set(runs) == {"annual_orders_job_group", *test_case.expected_child_statuses}
        assert all(
            runs[name]["status"] in statuses
            for name, statuses in test_case.expected_child_statuses.items()
        )
        assert (runs["marts_job"]["started_at"] is not None) == test_case.expected_marts_started
        assert datetime.fromisoformat(runs["staging_job"]["ended_at"]) <= datetime.fromisoformat(
            runs["marts_job"]["started_at"] or runs["staging_job"]["ended_at"]
        )
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT origin FROM sqb_runs WHERE run_id=?", (parent["run_id"],)
            ).fetchone() == (test_case.expected_origin,)
            assert (
                control.execute(
                    "SELECT parent_run_id, root_run_id FROM sqb_runs "
                    "WHERE kind='job' AND (parent_run_id=? OR root_run_id=?) ORDER BY job_key",
                    (parent["run_id"],) * 2,
                ).fetchall()
                == [(runs["annual_orders_job_group"]["run_id"],) * 2] * 2
            )
            assert (
                control.execute(
                    "SELECT status, skipped_because_of FROM sqb_run_nodes WHERE run_id=? AND node_key='model:totals'",
                    (runs["marts_job"]["run_id"],),
                ).fetchone()
                == test_case.expected_totals
            )
            (staging_reason,) = control.execute(
                "SELECT status_reason FROM sqb_runs WHERE run_id=?",
                (runs["staging_job"]["run_id"],),
            ).fetchone()
            assert staging_reason.startswith(test_case.expected_staging_reason), staging_reason
            assert control.execute(
                "SELECT status FROM sqb_run_nodes WHERE run_id=? AND node_key='model:broken_orders'",
                (runs["staging_job"]["run_id"],),
            ).fetchone() == (
                test_case.expected_broken_orders
                or {"success": "success", "warn": "success"}.get(
                    test_case.expected_status, "failed"
                ),
            )
            staging_nodes: list[tuple[str, str, str | None, str | None]] = control.execute(
                "SELECT n.node_key, n.status, "
                "json_extract(e.payload, '$.change.change.phase'), "
                "json_extract(e.payload, '$.change.change.error_message') "
                "FROM sqb_run_nodes n JOIN recall_events e "
                "ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' ORDER BY n.node_key",
                (runs["staging_job"]["run_id"],),
            ).fetchall()
            assert test_case.expected_staging_nodes in (None, staging_nodes), staging_nodes
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL AND root_run_id=?",
                (parent["run_id"],),
            ).fetchone() == (0,)
            launched: set[tuple[str, str | None]] = set()
            for (context,) in control.execute(
                "SELECT external_context FROM recall_invocations WHERE invocation_id LIKE 'worker/%'"
            ).fetchall():
                integration: dict[str, Any] = json.loads(context)["integration"]
                launched.add((integration["job_name"], integration.get("group_name")))
            assert ("staging_job", "annual_orders_job_group") in launched, worker.log.read_text()
            assert launched <= {
                ("staging_job", "annual_orders_job_group"),
                ("marts_job", "annual_orders_job_group"),
            }
        with duckdb.connect(str(project_dir / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows
            assert warehouse.sql(
                "SELECT DISTINCT sqlbuild_user FROM main._sqlbuild_runs"
            ).fetchall() == [
                (
                    {"schedule": "system:schedule", "sensor": "system:sensor"}[
                        test_case.expected_origin
                    ],
                )
            ]


@pytest.mark.parametrize(
    "test_case",
    [
        BlockedMemberTestCase(
            f"{name}, the retry succeeds",
            backend,
            expected_group="success",
            expected_marts_attempts=[("blocked", False), ("success", True)],
            expected_alerts=["staging_job"],
            expected_warehouse=[(11, 1)],
            expected_report_attempts=[("blocked", False), ("success", True)],
        )
        for name, backend in (("SQLite", "sqlite"), ("PostgreSQL", "postgres"))
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_held_back_by_another_s_failure_when_a_person_retries_the_failure_then_it_resumes_without_a_retry_or_alert_of_its_own(
    test_case: BlockedMemberTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with blocked_member_group(
        tmp_path, monkeypatch, test_case.backend, files=report_totals_files(tmp_path)
    ) as group:
        assert (group.marts["status"], group.marts["node_counts_json"]) == (
            "blocked",
            {"success": 1, "skipped": 1},
        ), group.worker.log.read_text()
        assert control_query(
            group.database,
            "SELECT status, skipped_because_of FROM sqb_run_nodes "
            "WHERE run_id=? AND node_key='model:totals'",
            group.marts["run_id"],
        ) == [("skipped", "model:broken_orders")]
        report: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, job_key="report_job"
        )
        assert control_query(
            group.database,
            "SELECT status, skipped_because_of FROM sqb_run_nodes "
            "WHERE run_id=? AND node_key='model:report_totals'",
            report["run_id"],
        ) == [("skipped", "model:broken_orders")], "the report names the root two members up"
        _ = group.feed.write_text("value\n17\n")
        assert retry_group_member(group, tmp_path / "control", "staging_job") == {"applied": True}
        open_gate(group.gate)
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == test_case.expected_group, group.worker.log.read_text()
        assert member_attempts(group.database, "marts_job") == test_case.expected_marts_attempts, (
            "the blocked member resumes after the retry, with no automatic attempt of its own"
        )
        assert (
            member_attempts(group.database, "report_job") == test_case.expected_report_attempts
        ), "the member blocked through marts resumes too, through its stored root"
        assert run_failure_alerts(group.database) == test_case.expected_alerts
    with duckdb.connect(
        str(group.worker.project / "warehouse.duckdb"), read_only=True
    ) as warehouse:
        assert warehouse.sql(BLOCKED_GROUP_WAREHOUSE).fetchall() == test_case.expected_warehouse


@pytest.mark.parametrize(
    "test_case",
    [
        BlockedMemberTestCase(
            f"{name}, nobody retries the failure",
            backend,
            expected_group="failed",
            expected_marts_attempts=[("blocked", False)],
            expected_alerts=["annual_orders_job_group", "staging_job"],
            expected_warehouse=[(11, 0)],
            expected_sensors=[
                "on_marts_blocked_sensor",
                "on_marts_root_sensor",
                "on_run_blocked_sensor",
            ],
            expected_run_keys=[
                "run:{marts}:after_blocked_job",
                "run:staging_job:model:broken_orders:marts_job:1:full",
                "platform:marts_job:staging_job:model:broken_orders:1",
            ],
        )
        for name, backend in (("SQLite", "sqlite"), ("PostgreSQL", "postgres"))
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_held_back_by_another_s_failure_when_nobody_retries_it_then_it_stays_blocked_and_only_blocked_sensors_fire_naming_its_root_cause(
    test_case: BlockedMemberTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with blocked_member_group(
        tmp_path, monkeypatch, test_case.backend, files=blocked_sensor_files()
    ) as group:
        assert (group.marts["status"], group.marts["node_counts_json"]) == (
            "blocked",
            {"success": 1, "skipped": 1},
        ), group.worker.log.read_text()
        open_gate(group.gate)
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == test_case.expected_group, group.worker.log.read_text()
        assert member_attempts(group.database, "marts_job") == test_case.expected_marts_attempts
        assert run_failure_alerts(group.database) == test_case.expected_alerts
        followed: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, job_key="after_blocked_job"
        )
        assert followed["status"] == "success", group.worker.log.read_text()
        wait_for_sensor_past(group, "on_marts_failed_sensor", group.marts["run_id"])
        wait_for_sensor_requests(group, len(test_case.expected_sensors))
        requests: list[tuple[str, str]] = sensor_requests(group.database)
        assert [name for name, _ in requests] == test_case.expected_sensors
        assert [run_key for _, run_key in requests] == [
            key.format(marts=group.marts["run_id"]) for key in test_case.expected_run_keys
        ]
    with duckdb.connect(
        str(group.worker.project / "warehouse.duckdb"), read_only=True
    ) as warehouse:
        assert warehouse.sql(BLOCKED_GROUP_WAREHOUSE).fetchall() == test_case.expected_warehouse


@pytest.mark.parametrize(
    "test_case",
    [
        BlockedProducerLoadTestCase(
            "SQLite, the member with the asset runs the loader",
            "sqlite",
            loader_job="marts_job",
            selections={"marts_job": "orders totals export_orders raw_exports"},
            expected_waits=["staging_job"],
            expected_nodes=[
                ("asset:export_orders", "skipped", "model:broken_orders"),
                ("model:orders", "success", None),
                ("model:totals", "skipped", "model:broken_orders"),
                ("source:raw_exports", "skipped", "model:broken_orders"),
            ],
        ),
        BlockedProducerLoadTestCase(
            "PostgreSQL, the member with the asset runs the loader",
            "postgres",
            loader_job="marts_job",
            selections={"marts_job": "orders totals export_orders raw_exports"},
            expected_waits=["staging_job"],
            expected_nodes=[
                ("asset:export_orders", "skipped", "model:broken_orders"),
                ("model:orders", "success", None),
                ("model:totals", "skipped", "model:broken_orders"),
                ("source:raw_exports", "skipped", "model:broken_orders"),
            ],
        ),
        BlockedProducerLoadTestCase(
            "SQLite, a member of its own runs the loader after the member with the asset",
            "sqlite",
            loader_job="exports_job",
            selections={"marts_job": "orders totals export_orders", "exports_job": "raw_exports"},
            expected_waits=["marts_job"],
            expected_nodes=[("source:raw_exports", "skipped", "model:broken_orders")],
        ),
        BlockedProducerLoadTestCase(
            "PostgreSQL, a member of its own runs the loader after the member with the asset",
            "postgres",
            loader_job="exports_job",
            selections={"marts_job": "orders totals export_orders", "exports_job": "raw_exports"},
            expected_waits=["marts_job"],
            expected_nodes=[("source:raw_exports", "skipped", "model:broken_orders")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_whose_producer_another_member_s_failure_blocks_when_the_group_runs_it_then_the_load_is_skipped_unrun(
    test_case: BlockedProducerLoadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = round_trip_loader_files(test_case, "Build exports.")
    with blocked_member_group(tmp_path, monkeypatch, test_case.backend, files=files) as group:
        open_gate(group.gate)
        ran: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, job_key=test_case.loader_job
        )
        assert ran["snapshot_generation"] == 1, group.worker.log.read_text()
        assert loader_member_outcome(group, test_case.loader_job, ran) == (
            test_case.expected_waits,
            test_case.expected_nodes,
            False,
        ), group.worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        SiblingAssetLoadTestCase(
            "SQLite, a failed asset blocks the loader in the next member, naming the asset",
            "sqlite",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/failing_export.py"
            ).read_text(),
            expected_group="failed",
            expected_marts="blocked",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            expected_recalled_load=[_FAILED_EXPORT_SKIP],
        ),
        SiblingAssetLoadTestCase(
            "SQLite, an asset kept below an export with nothing new soft-skips the loader, as one build does",
            "sqlite",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/unchanged_export.py"
            ).read_text(),
            expected_group="success",
            expected_marts="success",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            files={
                "python/nodes/assets/relay_export/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/relay_export.py"
                ).read_text()
            },
            loader_reads="relay_export",
            staging_select="stg_orders export_orders relay_export",
            expected_relay=[("skipped", "asset:export_orders")],
            expected_recalled_load=[_RELAYED_EXPORT_SKIP],
        ),
        SiblingAssetLoadTestCase(
            "SQLite, an asset that skips itself soft-skips the next member's loader, as one build does",
            "sqlite",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/self_skipping_export.py"
            )
            .read_text()
            .replace("export_totals", "export_orders"),
            expected_group="success",
            expected_marts="success",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            expected_recalled_load=[_SELF_SKIPPED_EXPORT_SKIP],
        ),
        SiblingAssetLoadTestCase(
            "PostgreSQL, a failed asset blocks the loader in the next member, naming the asset",
            "postgres",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/failing_export.py"
            ).read_text(),
            expected_group="failed",
            expected_marts="blocked",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            expected_recalled_load=[_FAILED_EXPORT_SKIP],
        ),
        SiblingAssetLoadTestCase(
            "PostgreSQL, an asset kept below an export with nothing new soft-skips the loader, as one build does",
            "postgres",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/unchanged_export.py"
            ).read_text(),
            expected_group="success",
            expected_marts="success",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            files={
                "python/nodes/assets/relay_export/asset.py": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/relay_export.py"
                ).read_text()
            },
            loader_reads="relay_export",
            staging_select="stg_orders export_orders relay_export",
            expected_relay=[("skipped", "asset:export_orders")],
            expected_recalled_load=[_RELAYED_EXPORT_SKIP],
        ),
        SiblingAssetLoadTestCase(
            "PostgreSQL, an asset that skips itself soft-skips the next member's loader, as one build does",
            "postgres",
            asset_source=Path(
                "benchmarks/duckshop/edge_cases/orchestration/self_skipping_export.py"
            )
            .read_text()
            .replace("export_totals", "export_orders"),
            expected_group="success",
            expected_marts="success",
            expected_load=("skipped", "asset:export_orders"),
            expected_loader_called=False,
            expected_recalled_load=[_SELF_SKIPPED_EXPORT_SKIP],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loader_reading_another_member_s_asset_when_the_group_runs_then_only_the_asset_s_failure_blocks_it(
    test_case: SiblingAssetLoadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_cases: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 11 AS amount",
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
                "[settings]\nallow_warehouse_round_trips = true\n"
            ),
            "sql/models/stg_orders.sql": (
                "MODEL (description 'Staged orders.', materialized table);\nSELECT 11 AS amount\n"
            ),
            "python/nodes/assets/export_orders/asset.py": test_case.asset_source,
            "python/nodes/loads/raw_exports/loader.py": (
                (edge_cases / "blocked_producer_loader.py")
                .read_text()
                .replace("export_orders", test_case.loader_reads)
            ),
            "sql/sources/raw_exports.yml": (edge_cases / "blocked_producer_loader.yml").read_text(),
            "orchestration/jobs/staging_job.toml": (
                'name = "staging_job"\ndescription = "Stage and export orders."\n'
                f'select = "{test_case.staging_select}"\n'
            ),
            "orchestration/jobs/marts_job.toml": (
                'name = "marts_job"\ndescription = "Load the export back."\n'
                'select = "raw_exports"\n'
            ),
            "orchestration/job_groups/annual_orders_job_group.toml": (
                'name = "annual_orders_job_group"\n'
                'description = "Export, then load the export back."\n'
                'jobs = ["marts_job", "staging_job"]\n'
            ),
        }
        | test_case.files,
        queued=("annual_orders_job_group",),
    )
    with (
        control_database(test_case.backend) as url,
        scheduled_worker(tmp_path, monkeypatch, case, database_url=url) as worker,
    ):
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        database: str = url or f"sqlite://{worker.control_store}"
        statuses: dict[str, str] = dict(
            control_query(
                database,
                "SELECT job_key, status FROM sqb_runs WHERE root_run_id=? AND kind='job'",
                group["run_id"],
            )
        )
        load: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT n.status, n.skipped_because_of FROM sqb_run_nodes n "
            "JOIN sqb_runs r ON r.run_id=n.run_id "
            "WHERE r.root_run_id=? AND r.job_key='marts_job' AND n.node_key='source:raw_exports'",
            group["run_id"],
        )
        relay: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT n.status, n.skipped_because_of FROM sqb_run_nodes n "
            "JOIN sqb_runs r ON r.run_id=n.run_id "
            "WHERE r.root_run_id=? AND r.job_key='staging_job' AND n.node_key='asset:relay_export'",
            group["run_id"],
        )
        assert (
            group["status"],
            statuses.get("marts_job"),
            [tuple(row) for row in load],
            [tuple(row) for row in relay],
            bool(list(worker.project.rglob("raw_exports.called"))),
            recalled_skip_causes(database, "raw_exports"),
        ) == (
            test_case.expected_group,
            test_case.expected_marts,
            [test_case.expected_load],
            test_case.expected_relay,
            test_case.expected_loader_called,
            test_case.expected_recalled_load,
        ), worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        BlockedProducerLoadTestCase(
            "SQLite, a person retries the member with the asset and the loader",
            "sqlite",
            loader_job="marts_job",
            selections={"marts_job": "orders totals export_orders raw_exports"},
            expected_waits=["staging_job"],
            expected_nodes=[
                ("asset:export_orders", "skipped", "model:broken_orders"),
                ("model:orders", "success", None),
                ("model:totals", "skipped", "model:broken_orders"),
                ("source:raw_exports", "skipped", "model:broken_orders"),
            ],
        ),
        BlockedProducerLoadTestCase(
            "PostgreSQL, a person retries the member with the asset and the loader",
            "postgres",
            loader_job="marts_job",
            selections={"marts_job": "orders totals export_orders raw_exports"},
            expected_waits=["staging_job"],
            expected_nodes=[
                ("asset:export_orders", "skipped", "model:broken_orders"),
                ("model:orders", "success", None),
                ("model:totals", "skipped", "model:broken_orders"),
                ("source:raw_exports", "skipped", "model:broken_orders"),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_whose_producer_another_member_s_failure_blocks_when_a_person_retries_its_member_on_a_newer_version_then_the_load_is_skipped_unrun(
    test_case: BlockedProducerLoadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = round_trip_loader_files(test_case, "Build exports.")
    with blocked_member_group(tmp_path, monkeypatch, test_case.backend, files=files) as group:
        open_gate(group.gate)
        _ = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, job_key=test_case.loader_job
        )
        write_files(
            project_dir=group.worker.project,
            files=round_trip_loader_files(test_case, "Build exports again."),
        )
        published: subprocess.CompletedProcess[str] = publish_generation(
            group.worker.project, group.worker.api, 2
        )
        assert published.returncode == 0, published.stderr
        assert retry_group_member(
            group, tmp_path / "control", test_case.loader_job, scope="whole_job"
        ) == {"applied": True}
        retry_id: str = str(
            control_query(
                group.database,
                "SELECT run_id FROM sqb_runs WHERE job_key=? ORDER BY queued_at DESC",
                test_case.loader_job,
            )[0][0]
        )
        retried: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=retry_id
        )
        assert retried["snapshot_generation"] == 2, group.worker.log.read_text()
        assert loader_member_outcome(group, test_case.loader_job, retried) == (
            test_case.expected_waits,
            test_case.expected_nodes,
            False,
        ), group.worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        MemberRetryFunctionTestCase(
            f"{name}, {variant}",
            backend,
            republished_amount=amount,
            republished_group=group_files,
            expected_generation=generation,
            expected_functions=functions,
            expected_skipped=skipped,
            expected_nodes=nodes,
            expected_amounts=[(amount_built,)],
        )
        for (name, backend), (
            variant,
            amount,
            group_files,
            generation,
            functions,
            skipped,
            nodes,
            amount_built,
        ) in product(
            (("SQLite", "sqlite"), ("PostgreSQL", "postgres")),
            (
                (
                    "a newer version that changes another member",
                    '__udf("order_double")(CAST(value AS INTEGER))',
                    {},
                    2,
                    ["udf:order_double"],
                    [],
                    [("model:broken_orders", "success"), ("udf:order_double", "success")],
                    34,
                ),
                (
                    "a newer version on which the failed model also calls another function",
                    '__udf("order_bonus")(__udf("order_double")(CAST(value AS INTEGER)))',
                    {},
                    2,
                    ["udf:order_bonus", "udf:order_double"],
                    [],
                    [
                        ("model:broken_orders", "success"),
                        ("udf:order_bonus", "success"),
                        ("udf:order_double", "success"),
                    ],
                    35,
                ),
                (
                    # Both unfinished members stay on the version the group started on.
                    "a newer version that removes another member from the group",
                    '__udf("order_bonus")(__udf("order_double")(CAST(value AS INTEGER)))',
                    {
                        "orchestration/job_groups/annual_orders_job_group.toml": (
                            'name = "annual_orders_job_group"\n'
                            'description = "Stage, build marts, then the gated orders."\n'
                            'jobs = ["marts_job", "staging_job"]\n'
                        )
                    },
                    1,
                    ["udf:order_double"],
                    [(2, "group_changed", "changes the job group's members or their order")] * 2,
                    [("model:broken_orders", "success"), ("udf:order_double", "success")],
                    34,
                ),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_member_model_that_calls_a_function_when_a_person_retries_its_unfinished_nodes_then_the_retry_builds_its_functions_on_the_newest_version_it_fits(
    test_case: MemberRetryFunctionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = member_retry_function_files(
        tmp_path / "feed.csv", '__udf("order_double")(CAST(value AS INTEGER))'
    )
    with blocked_member_group(tmp_path, monkeypatch, test_case.backend, files=files) as group:
        wait_until_gate_read(group)
        write_files(
            project_dir=group.worker.project,
            files=member_retry_function_files(group.feed, test_case.republished_amount)
            | {
                "orchestration/jobs/gate_job.toml": (
                    'name = "gate_job"\ndescription = "Build after marts, again."\n'
                    'select = "gate_orders"\n'
                )
            }
            | test_case.republished_group,
        )
        published: subprocess.CompletedProcess[str] = publish_generation(
            group.worker.project, group.worker.api, 2
        )
        assert published.returncode == 0, published.stderr
        _ = group.feed.write_text("value\n17\n")
        assert retry_group_member(group, tmp_path / "control", "staging_job") == {"applied": True}
        retry_id: str = str(
            control_query(
                group.database,
                "SELECT run_id FROM sqb_runs WHERE job_key='staging_job' ORDER BY queued_at DESC",
            )[0][0]
        )
        open_gate(group.gate)
        retried: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=retry_id
        )
        assert (retried["status"], retried["snapshot_generation"]) == (
            "success",
            test_case.expected_generation,
        ), group.worker.log.read_text()
        assert (
            control_query(
                group.database,
                "SELECT node_key, status FROM sqb_run_nodes "
                "WHERE run_id=? AND kind='node' ORDER BY node_key",
                retry_id,
            )
            == test_case.expected_nodes
        )
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == "success", group.worker.log.read_text()
        # The retry, and marts_job's rerun of the totals it held back, each create exactly the
        # functions they froze: a function only an upstream model calls is that model's.
        assert {
            job_key: started_and_frozen_functions(group.database, run_id)
            for job_key, run_id in control_query(
                group.database, "SELECT job_key, run_id FROM sqb_runs WHERE origin='rerun'"
            )
        } == {
            "staging_job": (test_case.expected_functions, test_case.expected_functions),
            "marts_job": ([], []),
        }
        assert (
            sorted(
                (skip["generation"], skip["reason_code"], skip["message"])
                for skip in ended["skipped_versions"]
            )
            == test_case.expected_skipped
        )
        # Each job that stayed on the old version is one alert, though the group succeeded.
        alerts: list[dict[str, Any]] = version_skip_alerts(group)
        assert (
            sorted(
                (alert["skipped_generation"], alert["reason_code"], alert["message"])
                for alert in alerts
            )
            == test_case.expected_skipped
        )
        assert {(alert["job_group_run_id"], alert["started_generation"]) for alert in alerts} <= {
            (group.group_id, 1)
        }
        with restarted_scheduler(group):
            assert version_skip_alerts(group) == alerts
    with duckdb.connect(
        str(group.worker.project / "warehouse.duckdb"), read_only=True
    ) as warehouse:
        assert (
            warehouse.sql("SELECT amount FROM broken_orders").fetchall()
            == test_case.expected_amounts
        )


@pytest.mark.parametrize(
    "test_case",
    [
        SelfSkippingRetryTestCase(
            f"{name}, the retry builds only new assets that skip themselves",
            backend,
            expected_first_reasons=(
                "asset:export_summary failed",
                "asset:export_totals failed",
            ),
            expected_retry=("success", 2, _COMPLETED),
            expected_nodes=[
                ("asset:export_summary", "skipped", None),
                ("asset:export_totals", "skipped", None),
            ],
        )
        for name, backend in (("SQLite", "sqlite"), ("PostgreSQL", "postgres"))
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_whose_assets_failed_when_a_person_retries_them_on_a_version_where_they_skip_themselves_then_the_retry_succeeds(
    test_case: SelfSkippingRetryTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    self_skipping: str = Path(
        "benchmarks/duckshop/edge_cases/orchestration/self_skipping_export.py"
    ).read_text()
    failing: str = self_skipping.replace(
        'return ctx.skip(reason="the export is not set up yet")',
        'raise RuntimeError("the export target is unreachable")',
    )
    assert failing != self_skipping

    def exports(source: str) -> dict[str, str]:
        return {
            f"python/nodes/assets/{name}/asset.py": source.replace("export_totals", name)
            for name in ("export_totals", "export_summary")
        }

    # gate_job also reads what export_job stages, so it waits for marts_job and export_job, then
    # holds the group run open on the gate until the retry is queued.
    gate: str = blocked_group_files(tmp_path / "feed.csv", tmp_path / "gate.fifo")[
        "sql/models/gate_orders.sql"
    ]
    files: dict[str, str] = exports(failing) | {
        "sql/models/export_orders.sql": (
            "MODEL (description 'Orders to export.', materialized table);\n"
            'SELECT amount FROM __ref("stg_orders")\n'
        ),
        "sql/models/gate_orders.sql": gate.replace(
            '__ref("orders") AS o', '__ref("orders") AS o CROSS JOIN __ref("export_orders") AS e'
        ),
        "orchestration/jobs/export_job.toml": (
            'name = "export_job"\ndescription = "Export orders."\n'
            'select = "export_orders export_totals export_summary"\n'
        ),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Stage, build marts, export, then the gated orders."\n'
            'jobs = ["marts_job", "staging_job", "export_job", "gate_job"]\n'
        ),
    }
    with blocked_member_group(tmp_path, monkeypatch, test_case.backend, files=files) as group:
        first: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, job_key="export_job"
        )
        assert first["status"] == "failed", group.worker.log.read_text()
        ((first_reason,),) = control_query(
            group.database, "SELECT status_reason FROM sqb_runs WHERE run_id=?", first["run_id"]
        )
        assert str(first_reason).startswith(test_case.expected_first_reasons), first_reason
        assert "unreachable" not in str(first_reason), "the reason never quotes the error"
        # gate_job checks the files against its pinned snapshot before it runs, so changing
        # them earlier refuses it and ends the group run before the retry.
        wait_until_gate_read(group)
        write_files(project_dir=group.worker.project, files=exports(self_skipping))
        published: subprocess.CompletedProcess[str] = publish_generation(
            group.worker.project, group.worker.api, 2
        )
        assert published.returncode == 0, published.stderr
        assert retry_group_member(group, tmp_path / "control", "export_job") == {"applied": True}
        retry_id: str = str(
            control_query(
                group.database,
                "SELECT run_id FROM sqb_runs WHERE job_key='export_job' ORDER BY queued_at DESC",
            )[0][0]
        )
        open_gate(group.gate)
        retried: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=retry_id
        )
        ((retry_reason,),) = control_query(
            group.database, "SELECT status_reason FROM sqb_runs WHERE run_id=?", retry_id
        )
        assert (
            retried["status"],
            retried["snapshot_generation"],
            retry_reason,
        ) == test_case.expected_retry, group.worker.log.read_text()
        assert (
            control_query(
                group.database,
                "SELECT node_key, status, skipped_because_of FROM sqb_run_nodes "
                "WHERE run_id=? AND kind='node' ORDER BY node_key",
                retry_id,
            )
            == test_case.expected_nodes
        )


@pytest.mark.parametrize(
    "test_case",
    [
        HeldBackMemberTestCase(
            "SQLite, it has nothing of its own to run",
            "sqlite",
            files=NOTHING_OF_ITS_OWN_FILES,
            files_after_publication={},
            expected_marts=("blocked", {"skipped": 1}),
            expected_alerts=["annual_orders_job_group", "staging_job"],
        ),
        HeldBackMemberTestCase(
            "PostgreSQL, it has nothing of its own to run",
            "postgres",
            files=NOTHING_OF_ITS_OWN_FILES,
            files_after_publication={},
            expected_marts=("blocked", {"skipped": 1}),
            expected_alerts=["annual_orders_job_group", "staging_job"],
        ),
        HeldBackMemberTestCase(
            "SQLite, its env file breaks after publication, so nothing runs",
            "sqlite",
            files={},
            files_after_publication={".env": "not a pair\n"},
            expected_marts=("failed", {"skipped": 2}),
            expected_alerts=["annual_orders_job_group", "gate_job", "marts_job", "staging_job"],
        ),
        HeldBackMemberTestCase(
            "PostgreSQL, its env file breaks after publication, so nothing runs",
            "postgres",
            files={},
            files_after_publication={".env": "not a pair\n"},
            expected_marts=("failed", {"skipped": 2}),
            expected_alerts=["annual_orders_job_group", "gate_job", "marts_job", "staging_job"],
        ),
        HeldBackMemberTestCase(
            "SQLite, a provider fails to close after its own nodes succeeded",
            "sqlite",
            files=FAILING_TEARDOWN_FILES,
            files_after_publication={},
            expected_marts=("failed", {"skipped": 1, "success": 2}),
            expected_alerts=["annual_orders_job_group", "marts_job", "staging_job"],
            expected_marts_reason=_LEDGER_CLOSE_FAILED,
        ),
        HeldBackMemberTestCase(
            "PostgreSQL, a provider fails to close after its own nodes succeeded",
            "postgres",
            files=FAILING_TEARDOWN_FILES,
            files_after_publication={},
            expected_marts=("failed", {"skipped": 1, "success": 2}),
            expected_alerts=["annual_orders_job_group", "marts_job", "staging_job"],
            expected_marts_reason=_LEDGER_CLOSE_FAILED,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_held_back_by_another_s_failure_when_it_ends_then_it_is_blocked_only_if_its_own_command_succeeded(
    test_case: HeldBackMemberTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with blocked_member_group(
        tmp_path,
        monkeypatch,
        test_case.backend,
        files=test_case.files,
        files_after_publication=test_case.files_after_publication,
    ) as group:
        assert (
            group.marts["status"],
            group.marts["node_counts_json"],
        ) == test_case.expected_marts, group.worker.log.read_text()
        assert test_case.expected_marts_reason in str(group.marts["status_reason"]), group.marts
        open_gate(group.gate)
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == "failed", group.worker.log.read_text()
        assert run_failure_alerts(group.database) == test_case.expected_alerts


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a failing unit test fails its model, and what reads it is skipped because of it",
            "SELECT 3 AS amount",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('stg_orders', 'order_totals')",
            "failed",
            [(0,)],
            files={
                "sql/models/raw_orders.sql": (
                    "MODEL (description 'Raw orders.', materialized table);\n"
                    "SELECT 1 AS order_id, 10 AS amount\n"
                ),
                "sql/models/stg_orders.sql": (
                    "MODEL (description 'Staged orders.', materialized table);\n"
                    'SELECT order_id, amount * 2 AS amount FROM __ref("raw_orders")\n'
                ),
                "sql/models/order_totals.sql": (
                    "MODEL (description 'Order totals.', materialized table);\n"
                    'SELECT SUM(amount) AS total FROM __ref("stg_orders")\n'
                ),
                "tests/unit/test_stg_orders.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_unit_test.sql"
                ).read_text(),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders raw_orders stg_orders order_totals"\n'
                ),
            },
            expected_run_nodes=[
                (
                    "model:order_totals",
                    "skipped",
                    None,
                    "sql_test:stg_orders__doubles_amounts",
                    "upstream stg_orders__doubles_amounts failed",
                ),
                ("model:orders", "success", None, None, None),
                ("model:raw_orders", "success", None, None, None),
                (
                    "model:stg_orders",
                    "failed",
                    "T003",
                    None,
                    "test 'stg_orders__doubles_amounts' failed for models: stg_orders",
                ),
            ],
        ),
        WorkerExecutionTestCase(
            "a failing case of a parameterised test fails its model",
            "SELECT 3 AS amount",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('stg_orders', 'order_totals')",
            "failed",
            [(0,)],
            files={
                "sql/models/raw_orders.sql": (
                    "MODEL (description 'Raw orders.', materialized table);\n"
                    "SELECT 1 AS order_id, 10 AS amount\n"
                ),
                "sql/models/stg_orders.sql": (
                    "MODEL (description 'Staged orders.', materialized table);\n"
                    'SELECT order_id, amount * 2 AS amount FROM __ref("raw_orders")\n'
                ),
                "sql/models/order_totals.sql": (
                    "MODEL (description 'Order totals.', materialized table);\n"
                    'SELECT SUM(amount) AS total FROM __ref("stg_orders")\n'
                ),
                "tests/unit/test_stg_orders.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_unit_test_cases.sql"
                ).read_text(),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders raw_orders stg_orders order_totals"\n'
                ),
            },
            expected_run_nodes=[
                (
                    "model:order_totals",
                    "skipped",
                    None,
                    "sql_test:stg_orders__doubles_case_amounts [ten]",
                    "upstream stg_orders__doubles_case_amounts [ten] failed",
                ),
                ("model:orders", "success", None, None, None),
                ("model:raw_orders", "success", None, None, None),
                (
                    "model:stg_orders",
                    "failed",
                    "T003",
                    None,
                    "test 'stg_orders__doubles_case_amounts [ten]' failed for models: stg_orders",
                ),
            ],
        ),
        WorkerExecutionTestCase(
            "a failing assertion fails the model it reads, with no expected output",
            "SELECT 3 AS amount",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('stg_orders', 'order_totals')",
            "failed",
            [(0,)],
            files={
                "sql/models/raw_orders.sql": (
                    "MODEL (description 'Raw orders.', materialized table);\n"
                    "SELECT 1 AS order_id, 10 AS amount\n"
                ),
                "sql/models/stg_orders.sql": (
                    "MODEL (description 'Staged orders.', materialized table);\n"
                    'SELECT order_id, amount * 2 AS amount FROM __ref("raw_orders")\n'
                ),
                "sql/models/order_totals.sql": (
                    "MODEL (description 'Order totals.', materialized table);\n"
                    'SELECT SUM(amount) AS total FROM __ref("stg_orders")\n'
                ),
                "tests/unit/test_stg_orders.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_unit_test_assert.sql"
                ).read_text(),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders raw_orders stg_orders order_totals"\n'
                ),
            },
            expected_run_nodes=[
                (
                    "model:order_totals",
                    "skipped",
                    None,
                    "sql_test:stg_orders__amounts_stay_small",
                    "upstream stg_orders__amounts_stay_small failed",
                ),
                ("model:orders", "success", None, None, None),
                ("model:raw_orders", "success", None, None, None),
                (
                    "model:stg_orders",
                    "failed",
                    "T003",
                    None,
                    "test 'stg_orders__amounts_stay_small' failed for models: assertion amounts_stay_small",
                ),
            ],
        ),
        WorkerExecutionTestCase(
            "a failing function test fails its function, and the models calling it are skipped because of it",
            "SELECT 3 AS amount",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('stg_orders', 'order_totals')",
            "failed",
            [(0,)],
            files={
                "sql/functions/sql/udf__order_band.sql": (
                    "FUNCTION (description 'Size band of an order amount.', "
                    "arguments (amount INT), returns VARCHAR);\n"
                    "CASE WHEN amount >= 20 THEN 'large' ELSE 'small' END\n"
                ),
                "sql/models/raw_orders.sql": (
                    "MODEL (description 'Raw orders.', materialized table);\n"
                    "SELECT 1 AS order_id, 10 AS amount\n"
                ),
                "sql/models/stg_orders.sql": (
                    "MODEL (description 'Staged orders.', materialized table);\n"
                    'SELECT order_id, __udf("udf__order_band")(amount) AS band FROM __ref("raw_orders")\n'
                ),
                "sql/models/order_totals.sql": (
                    "MODEL (description 'Order totals.', materialized table);\n"
                    'SELECT band, COUNT(*) AS orders FROM __ref("stg_orders") GROUP BY band\n'
                ),
                "tests/unit/test_udf__order_band.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_function_test.sql"
                ).read_text(),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders raw_orders udf__order_band stg_orders order_totals"\n'
                ),
            },
            expected_run_nodes=[
                (
                    "model:order_totals",
                    "skipped",
                    None,
                    "sql_test:udf__order_band__labels_amounts",
                    "upstream udf__order_band__labels_amounts failed",
                ),
                ("model:orders", "success", None, None, None),
                ("model:raw_orders", "success", None, None, None),
                (
                    "model:stg_orders",
                    "skipped",
                    None,
                    "sql_test:udf__order_band__labels_amounts",
                    "upstream udf__order_band__labels_amounts failed",
                ),
                (
                    "udf:udf__order_band",
                    "failed",
                    "T003",
                    None,
                    "test 'udf__order_band__labels_amounts' failed for models: udf "
                    "udf__order_band__labels_amounts",
                ),
            ],
        ),
        WorkerExecutionTestCase(
            "a passing function test releases its function, and the models calling it build",
            "SELECT 3 AS amount",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('stg_orders', 'order_totals')",
            "success",
            [(2,)],
            files={
                "sql/functions/sql/udf__order_band.sql": (
                    "FUNCTION (description 'Size band of an order amount.', "
                    "arguments (amount INT), returns VARCHAR);\n"
                    "CASE WHEN amount >= 20 THEN 'large' ELSE 'small' END\n"
                ),
                "sql/models/raw_orders.sql": (
                    "MODEL (description 'Raw orders.', materialized table);\n"
                    "SELECT 1 AS order_id, 10 AS amount\n"
                ),
                "sql/models/stg_orders.sql": (
                    "MODEL (description 'Staged orders.', materialized table);\n"
                    'SELECT order_id, __udf("udf__order_band")(amount) AS band FROM __ref("raw_orders")\n'
                ),
                "sql/models/order_totals.sql": (
                    "MODEL (description 'Order totals.', materialized table);\n"
                    'SELECT band, COUNT(*) AS orders FROM __ref("stg_orders") GROUP BY band\n'
                ),
                "tests/unit/test_udf__order_band.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_function_test.sql"
                )
                .read_text()
                .replace("(5, 'large')", "(5, 'small')"),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders raw_orders udf__order_band stg_orders order_totals"\n'
                ),
            },
            expected_run_nodes=[
                ("model:order_totals", "success", None, None, None),
                ("model:orders", "success", None, None, None),
                ("model:raw_orders", "success", None, None, None),
                ("model:stg_orders", "success", None, None, None),
                ("udf:udf__order_band", "success", None, None, None),
            ],
        ),
        WorkerExecutionTestCase(
            "a job's full_refresh, run_tests and ignore_audit_failures act as the global flags did",
            "SELECT 7 AS amount",
            "SELECT count(*) FROM parity_events",
            "success",
            [(1,)],
            files={
                "sql/functions/sql/udf__band.sql": (
                    "FUNCTION (description 'Band.', arguments (amount INT), returns VARCHAR);\n"
                    "CASE WHEN amount >= 20 THEN 'large' ELSE 'small' END\n"
                ),
                "sql/models/parity_lookup.sql": (
                    "MODEL (description 'Lookup.', materialized table, "
                    "columns (id (type INTEGER, audits [not_null])));\n"
                    "SELECT CAST(NULL AS INTEGER) AS id\n"
                ),
                "sql/models/parity_events.sql": (
                    "MODEL (description 'Events.', materialized incremental, "
                    "incremental_strategy append);\n"
                    'SELECT 1 AS event_id, __udf("udf__band")(5) AS band\n'
                ),
                "tests/unit/test_parity_events.sql": (
                    "TEST();\n\nWITH\n__ref__parity_lookup AS (SELECT 1 AS id),\n"
                    "__expected__parity_events AS (SELECT 99 AS event_id, 'x' AS band)\nSELECT 1\n"
                ),
                "sql/audits/singular/events_have_lookups.sql": (
                    'AUDIT (name "events_have_lookups", severity error);\n'
                    'SELECT e.event_id FROM __ref("parity_events") e '
                    'LEFT JOIN __ref("parity_lookup") l ON e.event_id = l.id WHERE l.id IS NULL\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders udf__band parity_lookup parity_events"\n'
                    "\n[settings]\nfull_refresh = true\nrun_tests = false\n"
                    "ignore_audit_failures = true\n"
                ),
            },
            expected_run_nodes=[
                ("model:orders", "success", None, None, None),
                ("model:parity_events", "success", None, None, None),
                ("model:parity_lookup", "success", None, None, None),
                ("udf:udf__band", "success", None, None, None),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_unit_test_when_a_worker_builds_then_its_model_fails_and_downstream_names_it(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, str | None, str | None, str | None]] = control.execute(
                "SELECT n.node_key, n.status, n.error_code, n.skipped_because_of, "
                "json_extract(e.payload, '$.change.change.error_message') "
                "FROM sqb_run_nodes n LEFT JOIN recall_events e "
                "ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' ORDER BY n.node_key",
                (run["run_id"],),
            ).fetchall()
        assert nodes == test_case.expected_run_nodes, worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


SINK_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[connections.delivered]\nkind = "filesystem"\nroot = "${ENV:SQB_TEST_SINK_ROOT}"\n'
        '[targets.development]\nschema = "main"\n'
        '[targets.development.sinks.serving]\nconnection = "delivered"\n'
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table,\n"
        "  sinks ((to serving, table orders, write_strategy replace)));\n"
        "SELECT 23 AS amount\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        PublishedSinkTestCase(
            "a job selecting a model with a sink publishes and runs on a worker",
            WorkerExecutionTestCase(
                "a scheduled build of a model with a sink",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files=SINK_PROJECT_FILES,
            ),
            [("model:orders", "success"), ("sink:orders.serving", "success")],
        ),
        PublishedSinkTestCase(
            "a job selecting only a sink runs the sink without building its model",
            WorkerExecutionTestCase(
                "a scheduled delivery of a sink",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(7,)],
                files={
                    **SINK_PROJECT_FILES,
                    "orchestration/jobs/annual_orders_job.toml": (
                        'name = "annual_orders_job"\ndescription = "Deliver orders."\n'
                        'select = "sink:orders.serving"\n'
                    ),
                },
                warehouse_setup=lambda path: (
                    duckdb.connect(str(path))
                    .execute("CREATE TABLE orders AS SELECT CAST(7 AS INTEGER) AS amount")
                    .close()
                ),
            ),
            [("sink:orders.serving", "success")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_sink_when_a_location_publishes_then_its_job_runs_on_a_worker(
    test_case: PublishedSinkTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("SQB_TEST_SINK_ROOT", str(tmp_path / "delivered"))
    with scheduled_worker(tmp_path, monkeypatch, test_case.execution) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        with sqlite3.connect(worker.control_store) as control:
            published: list[tuple[str, str]] = control.execute(
                "SELECT node_key, node_kind FROM sqb_snapshot_nodes WHERE node_kind = 'sink'"
            ).fetchall()
            nodes: list[tuple[str, str]] = control.execute(
                "SELECT node_key, status FROM sqb_run_nodes "
                "WHERE run_id=? AND kind='node' ORDER BY node_key",
                (run["run_id"],),
            ).fetchall()
        assert published == [("sink:orders.serving", "sink")]
        assert run["status"] == test_case.execution.expected_status, worker.log.read_text()
        assert nodes == test_case.expected_nodes, worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert (
                warehouse.sql(test_case.execution.warehouse_query).fetchall()
                == test_case.execution.expected_rows
            )


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a stale source blocks only its own branch",
            "SELECT 11 AS amount",
            "SELECT amount FROM orders UNION ALL SELECT return_id FROM returns ORDER BY 1",
            "failed",
            [(2,), (11,)],
            files={
                "sql/sources/raw.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_freshness_skip.yml"
                ).read_text(),
                "sql/models/stale_orders.sql": (
                    "MODEL (description 'Stale orders.', materialized table);\n"
                    'SELECT order_id FROM __source("raw_orders")\n'
                ),
                "sql/models/late_orders.sql": (
                    "MODEL (description 'Late orders.', materialized table);\n"
                    'SELECT order_id FROM __source("raw_orders")\n'
                ),
                "sql/models/returns.sql": (
                    "MODEL (description 'Returns.', materialized table);\n"
                    'SELECT return_id FROM __source("raw_returns")\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders stale_orders late_orders returns"\n'
                ),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_stale_source_when_a_worker_builds_then_blocked_nodes_finish_skipped_unstarted(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, bool]] = [
                (key, status, started is not None)
                for key, status, started in control.execute(
                    "SELECT node_key, status, started_at FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='node' ORDER BY node_key",
                    (run["run_id"],),
                )
            ]
        assert nodes == [
            ("model:late_orders", "skipped", False),
            ("model:orders", "success", True),
            ("model:returns", "success", True),
            ("model:stale_orders", "skipped", False),
        ], worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="a seed, a function, a table, a view, a source, the loader it waits for and an asset",
            model_sql=(
                'SELECT __udf("order_double")(CAST(order_id AS INTEGER)) AS amount '
                'FROM __source("raw_shipments")'
            ),
            warehouse_query="SELECT amount FROM order_view",
            expected_status="success",
            expected_rows=[(18,)],
            expected_node_count=7,
            files={
                "sql/sources/shipments.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.yml"
                ).read_text(),
                **node_module_files(
                    "python/nodes/loaders/shipments.py",
                    Path(
                        "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.py"
                    ).read_text(),
                ),
                "sql/seeds/order_codes.csv": "code\nA\n",
                "sql/seeds/order_codes.yml": (
                    "seeds:\n  - name: order_codes\n    description: Order codes.\n"
                    "    columns:\n      - name: code\n        type: VARCHAR\n"
                ),
                "sql/functions/sql/order_double.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/member_retry_functions/"
                    "order_double.sql"
                ).read_text(),
                "sql/models/order_view.sql": (
                    "MODEL (description 'Orders as a view.', materialized view);\n"
                    'SELECT amount FROM __ref("orders")\n'
                ),
                **node_module_files(
                    "python/nodes/fulfil.py",
                    "from sqlbuild.assets import AssetContext, asset\n"
                    "from sqlbuild.refs import model\n\n\n"
                    '@asset(depends_on=model("order_view"))\n'
                    "def fulfil(ctx: AssetContext) -> None:\n"
                    '    """Fulfil the orders."""\n',
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build every kind of node."\n'
                    'select = "+orders order_codes order_view fulfil"\n'
                ),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_every_buildable_kind_when_a_worker_builds_then_each_node_reports_its_start_before_it_finishes(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, bool]] = [
                (key, status, started is not None and started <= ended)
                for key, status, started, ended in control.execute(
                    "SELECT node_key, status, started_at, ended_at FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='node' ORDER BY node_key",
                    (run["run_id"],),
                )
            ]
    assert nodes == [
        ("asset:fulfil", "success", True),
        ("model:order_view", "success", True),
        ("model:orders", "success", True),
        ("seed:order_codes", "success", True),
        ("source:raw_shipments", "success", True),
        ("source:stage_shipments", "success", True),
        ("udf:order_double", "success", True),
    ], worker.log.read_text()
    assert run["status"] == test_case.expected_status, worker.log.read_text()
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="a failing seed audit fails its seed, and what reads it is skipped",
            model_sql="SELECT 3 AS amount",
            warehouse_query="SELECT count(*) FROM duckdb_tables() WHERE table_name='coded_orders'",
            expected_status="failed",
            expected_rows=[(0,)],
            files={
                "sql/seeds/order_codes.csv": "code\nA\nZ\n",
                "sql/seeds/order_codes.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/worker_failed_seed_audit.yml"
                ).read_text(),
                "sql/models/coded_orders.sql": (
                    "MODEL (description 'Coded orders.', materialized table);\n"
                    'SELECT code FROM __seed("order_codes")\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders order_codes coded_orders"\n'
                ),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_seed_audit_when_a_worker_builds_then_its_seed_fails_with_the_audit_error(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, str | None, str | None]] = control.execute(
                "SELECT n.node_key, n.status, n.error_code, "
                "json_extract(e.payload, '$.change.change.error_message') "
                "FROM sqb_run_nodes n LEFT JOIN recall_events e "
                "ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' ORDER BY n.node_key",
                (run["run_id"],),
            ).fetchall()
        assert nodes == [
            ("model:coded_orders", "skipped", None, "upstream order_codes failed"),
            ("model:orders", "success", None, None),
            (
                "seed:order_codes",
                "failed",
                "R006",
                "accepted_values (code) found 1 row, severity error; target table not replaced",
            ),
        ], worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="a model failing in its post-hook reports that phase",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT 1",
            expected_status="failed",
            expected_rows=[],
            files={
                "sql/models/orders.sql": (
                    "MODEL (description 'Orders.', materialized table, "
                    'post_hooks [inline_sql("SELECT * FROM missing_post_hook_table")]);\n'
                    "SELECT 1 AS amount\n"
                ),
            },
            expected_failed_phases=[("model:orders", "post_hook")],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_post_hook_when_a_worker_builds_then_the_node_reports_its_failure_phase(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            phases: list[tuple[str, str | None]] = control.execute(
                "SELECT n.node_key, json_extract(e.payload, '$.change.change.phase') "
                "FROM sqb_run_nodes n JOIN recall_events e ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' AND n.status='failed' ORDER BY n.node_key",
                (run["run_id"],),
            ).fetchall()
        assert phases == test_case.expected_failed_phases, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        FailedNodeReasonTestCase(
            description="a custom materialization reporting failure with no error says so",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT 1",
            expected_status="failed",
            expected_rows=[],
            files={
                "python/materializations/refuse_orders.py": (
                    "from sqlbuild.executor.custom.models import (\n"
                    "    MaterializationContext,\n"
                    "    MaterializationResult,\n"
                    ")\n\n\n"
                    "def materialize(ctx: MaterializationContext) -> MaterializationResult:\n"
                    "    return MaterializationResult(relation=ctx.destination, failed=True)\n"
                ),
                "sql/models/orders.sql": (
                    "MODEL (description 'Orders.', materialized refuse_orders);\n"
                    "SELECT 1 AS amount\n"
                ),
            },
            expected_failures=[
                (
                    "model:orders",
                    "custom materialization returned failure without an exception",
                    "custom_materialization",
                )
            ],
        ),
        FailedNodeReasonTestCase(
            description="a loader failing as it reads names the read phase",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT 1",
            expected_status="failed",
            expected_rows=[],
            expected_node_counts={"failed": 1, "skipped": 1},
            files={
                "python/nodes/loaders/raw_events/loader.py": (
                    "from sqlbuild.loaders import loader\n\n"
                    "@loader(write_strategy='replace')\n"
                    "def raw_events(ctx):\n"
                    "    '''Events from a feed that is down.'''\n"
                    "    raise RuntimeError('feed unavailable')\n"
                ),
                "sql/sources/raw.yml": (
                    "sources:\n"
                    "  - name: raw_events\n    description: Events.\n    managed: true\n"
                    "    columns:\n      - name: event_id\n        type: BIGINT\n"
                ),
                "sql/models/orders.sql": (
                    "MODEL (description 'Orders.', materialized table);\n"
                    'SELECT event_id AS amount FROM __source("raw_events")\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Load events and build orders."\n'
                    'select = "orders source:raw_events"\n'
                ),
            },
            expected_failures=[
                ("source:raw_events", "Loader read failed: RuntimeError: feed unavailable", "read")
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_node_when_a_worker_builds_then_its_finish_says_why_and_in_which_phase(
    test_case: FailedNodeReasonTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            failures: list[tuple[str, str, str | None]] = control.execute(
                "SELECT n.node_key, json_extract(e.payload, '$.change.change.error_message'), "
                "json_extract(e.payload, '$.change.change.phase') "
                "FROM sqb_run_nodes n JOIN recall_events e ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' AND n.status='failed' ORDER BY n.node_key",
                (run["run_id"],),
            ).fetchall()
        assert [
            (key, message.split(" (File ")[0], phase) for key, message, phase in failures
        ] == test_case.expected_failures, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        NodeWarningsTestCase(
            description="an asset naming a model by its relation name reports why it warned",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT 1",
            expected_status="warn",
            expected_rows=[],
            default_job_files={
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build and export orders."\n'
                    'select = "+asset:export_orders"\n'
                ),
            },
            files={
                "python/nodes/tasks/export/asset.py": (
                    "from sqlbuild.refs import model\n"
                    "from sqlbuild.assets import asset\n\n\n"
                    '@asset(depends_on=model("orders"))\n'
                    "def export_orders(ctx):\n"
                    '    """Export orders."""\n'
                    '    table = "ord" + "ers"\n'
                    '    ctx.query(f"SELECT count(*) FROM {table}")\n'
                ),
            },
            expected_warnings=[
                (
                    "asset:export_orders",
                    "warn",
                    1,
                    ["[P008] asset 'export_orders' named model:orders as 'orders'"],
                ),
                ("model:orders", "success", 0, []),
            ],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_that_warns_when_a_worker_builds_then_its_finish_carries_the_warnings_and_the_run_counts_them(
    test_case: NodeWarningsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, int, str | None]] = control.execute(
                "SELECT n.node_key, n.status, n.warning_count, "
                "json_extract(e.payload, '$.change.change.warnings') "
                "FROM sqb_run_nodes n JOIN recall_events e ON e.storage_id=n.finished_storage_id "
                "WHERE n.run_id=? AND n.kind='node' ORDER BY n.node_key",
                (run["run_id"],),
            ).fetchall()
        assert [
            (
                key,
                status,
                count,
                list(
                    map(lambda warning: warning.split(" in SQL;")[0], json.loads(warnings or "[]"))
                ),
            )
            for key, status, count, warnings in nodes
        ] == test_case.expected_warnings, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a run cancelled while its model's statement runs",
            Path(
                "benchmarks/duckshop/edge_cases/orchestration/local_worker_recovery.sql"
            ).read_text(),
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_running_build_when_its_run_is_cancelled_then_it_ends_cancelled_with_no_failed_node(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        cancel_running_statement(worker)
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str]] = control.execute(
                "SELECT node_key, status FROM sqb_run_nodes "
                "WHERE run_id=? AND kind='node' ORDER BY node_key",
                (run["run_id"],),
            ).fetchall()
        assert nodes == [("model:orders", "cancelled")], worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="opposing parent and independent child limits, capped by the launcher",
            model_sql="SELECT 11 AS amount",
            warehouse_query="SELECT amount FROM orders UNION ALL SELECT amount FROM inventory ORDER BY amount",
            expected_status="success",
            expected_rows=[(11,), (23,)],
            job_concurrency_limits={"orders_limit": 2, "inventory_limit": 2},
            launcher_settings={"job_concurrency_caps": {"orders_limit": 1, "inventory_limit": 1}},
            files={
                "sql/models/inventory.sql": (
                    "MODEL (description 'Inventory.', materialized table);\nSELECT 23 AS amount\n"
                ),
                "orchestration/jobs/orders_job.toml": (
                    'name = "orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders"\n'
                    "job_concurrency_limits = { inventory_limit = 1 }\n"
                ),
                "orchestration/jobs/inventory_job.toml": (
                    'name = "inventory_job"\n'
                    'description = "Build inventory."\n'
                    'select = "inventory"\n'
                    "job_concurrency_limits = { orders_limit = 1 }\n"
                ),
                "orchestration/job_groups/annual_orders_job_group.toml": (
                    'name = "annual_orders_job_group"\n'
                    'description = "Orders group."\n'
                    'jobs = ["orders_job"]\n'
                    "job_concurrency_limits = { orders_limit = 1 }\n"
                ),
                "orchestration/job_groups/annual_inventory_job_group.toml": (
                    'name = "annual_inventory_job_group"\n'
                    'description = "Inventory group."\n'
                    'jobs = ["inventory_job"]\n'
                    "job_concurrency_limits = { inventory_limit = 1 }\n"
                ),
            },
            default_job_files={},
            queued=("annual_orders_job_group", "annual_inventory_job_group"),
            store_setup=(
                "CREATE TABLE test_slot_claims (run_id TEXT, group_key TEXT, occupied INTEGER);\n"
                "CREATE TRIGGER test_observe_slots AFTER INSERT ON sqb_concurrency_slots BEGIN "
                "INSERT INTO test_slot_claims SELECT NEW.run_id, NEW.group_key, count(*) "
                "FROM sqb_concurrency_slots WHERE group_key=NEW.group_key; END;\n"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_opposing_group_limits_when_scheduled_then_each_group_holds_every_limit_and_both_finish(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        orders: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        inventory: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_inventory_job_group"
        )
        assert orders["status"] == inventory["status"] == "success", worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            assert [
                (job_key, group_key.rsplit("/", 1)[-1], occupied)
                for job_key, group_key, occupied in control.execute(
                    "SELECT r.job_key, c.group_key, max(c.occupied) FROM test_slot_claims c "
                    "JOIN sqb_runs r ON r.run_id=c.run_id GROUP BY r.job_key, c.group_key "
                    "ORDER BY r.job_key, c.group_key"
                )
            ] == [
                ("annual_inventory_job_group", "inventory_limit", 1),
                ("annual_inventory_job_group", "orders_limit", 1),
                ("annual_inventory_job_group", "warehouse.duckdb", 1),
                ("annual_orders_job_group", "inventory_limit", 1),
                ("annual_orders_job_group", "orders_limit", 1),
                ("annual_orders_job_group", "warehouse.duckdb", 1),
            ]
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE status='success' AND root_run_id IN (?, ?)",
                (orders["run_id"], inventory["run_id"]),
            ).fetchone() == (4,)
            assert control.execute("SELECT count(*) FROM sqb_concurrency_slots").fetchone() == (0,)
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        RetainedBaselineTestCase(
            description="the retained baseline starts, reports and resumes on its claim",
            expected_selection=["model:orders"],
            expected_hashed_nodes=frozenset({"model:orders", "model:stg_orders"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_retained_baseline_when_starting_a_worker_then_verification_and_claim_lifetime_are_native(
    test_case: RetainedBaselineTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = tmp_path / "project"
    write_files(project_dir=project_dir, files=TYPE_PROOF_FILES)
    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=project_dir)
    project: CompiledProjectView = build_compiled_project(
        discovered_inputs=discovered,
        adapter=DuckDbAdapter(),
        resolved_connection={"database": "warehouse", "schema": "main"},
    )
    with snapshot_api(tmp_path / "control") as api:
        metadata: dict[str, Any] = METADATA | {"location_id": api.location_id}
        baseline: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            project, json.dumps(metadata), project_dir, discovered_inputs=discovered
        )
        publication: dict[str, Any] = json.loads(baseline.publish(api.url, api.bearer))
        claim: ClaimedWorker = claimed_worker(tmp_path / "control", api, publication)
        identity: tuple[str, str] = (claim.run_id, claim.claim_id)
        runs_url: str = f"{api.url}/api/locations/{api.location_id}/targets/development/runs"
        location_headers: dict[str, str] = {**bearer_headers(api.bearer)}
        with pytest.raises(RuntimeError, match="does not match"):
            _ = baseline.start_worker(api.url, claim.bearer, (claim.run_id, str(uuid4())))
        with baseline.start_worker(api.url, claim.bearer, identity) as worker:
            execution: dict[str, Any] = json.loads(worker.execution_json())
            assert execution["claim"]["request"]["selection"] == test_case.expected_selection
            assert execution["claim"]["request"]["settings"] == {"full_refresh": True}
            assert frozenset(execution["node_hashes"]) == test_case.expected_hashed_nodes
            assert not worker.cancel_requested()
            event_id: str = str(uuid4())
            change: str = json.dumps({"kind": "node_started", "node_key": "model:orders"})
            assert worker.report(event_id, change)
            assert not worker.report(event_id, change)
            assert claim.bearer not in repr(worker)
        worker.close()
        assert worker.cancel_requested()
        with pytest.raises(RuntimeError, match="closed"):
            _ = worker.execution_json()
        with pytest.raises(RuntimeError, match="closed"):
            _ = worker.report(str(uuid4()), change)
        with pytest.raises(RuntimeError, match="closed"), worker:
            pytest.fail("closed worker cannot be entered")
        # Closing an interpreter-side owner is not proof of physical warehouse termination.
        with urlopen(Request(runs_url, headers=location_headers), timeout=5) as response:
            assert json.load(response)["runs"][0]["status"] == "running"
        with baseline.start_worker(api.url, claim.bearer, identity) as resumed:
            assert resumed.report(
                str(uuid4()),
                json.dumps(
                    {
                        "kind": "node_finished",
                        "node_key": "model:orders",
                        "outcome": "success",
                        "rows_affected": 7,
                        "error_code": None,
                        "skipped_because_of": None,
                    }
                ),
            )
            assert resumed.report(
                str(uuid4()),
                json.dumps(
                    {
                        "kind": "finished",
                        "outcome": "success",
                        "reason": "worker execution completed",
                        "exit_code": 0,
                    }
                ),
            )
        with urlopen(Request(runs_url, headers=location_headers), timeout=5) as response:
            result: dict[str, Any] = json.load(response)["runs"][0]
        assert result["status"] == "success"
        assert result["node_counts_json"] == {"success": 1}


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotWorkerTestCase(
            description="unselected dependency drift",
            model_file="sql/models/stg_orders.sql",
            model_sql=TYPE_PROOF_FILES["sql/models/stg_orders.sql"].replace(
                "CAST(5 AS INTEGER)", "CAST(17 AS INTEGER)"
            ),
            expected_reason="run process node content differs from the pinned snapshot: model:stg_orders",
        ),
        SnapshotWorkerTestCase(
            description="selected model drift",
            model_file="sql/models/orders.sql",
            model_sql=TYPE_PROOF_FILES["sql/models/orders.sql"].replace(
                "SELECT order_id, amount", "SELECT order_id, amount * CAST(2 AS BIGINT) AS amount"
            ),
            expected_reason="run process node content differs from the pinned snapshot: model:orders",
        ),
        SnapshotWorkerTestCase(
            description="a model added after the snapshot was published",
            model_file="sql/models/returns.sql",
            model_sql=(
                "MODEL (description 'Returned orders.',\n"
                "  columns (order_id (type INTEGER)),\n"
                ");\n\n"
                "SELECT CAST(1 AS INTEGER) AS order_id\n"
            ),
            expected_reason=(
                "run process node set differs from the pinned snapshot: model:returns is not in it"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_project_changed_after_publishing_when_starting_a_worker_then_the_run_fails_naming_the_difference(
    test_case: SnapshotWorkerTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = tmp_path / "project"
    write_files(project_dir=project_dir, files=TYPE_PROOF_FILES)
    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=project_dir)
    project: CompiledProjectView = build_compiled_project(
        discovered_inputs=discovered,
        adapter=DuckDbAdapter(),
        resolved_connection={"database": "warehouse", "schema": "main"},
    )
    with snapshot_api(tmp_path / "control") as api:
        metadata: dict[str, Any] = METADATA | {"location_id": api.location_id}
        baseline: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            project, json.dumps(metadata), project_dir, discovered_inputs=discovered
        )
        publication: dict[str, Any] = json.loads(baseline.publish(api.url, api.bearer))
        claim: ClaimedWorker = claimed_worker(tmp_path / "control", api, publication)
        write_files(
            project_dir=project_dir,
            files=TYPE_PROOF_FILES | {test_case.model_file: test_case.model_sql},
        )
        discovered = discover_project_inputs(project_dir=project_dir)
        drifted: CompiledProjectView = build_compiled_project(
            discovered_inputs=discovered,
            adapter=DuckDbAdapter(),
            resolved_connection={"database": "warehouse", "schema": "main"},
        )
        wrong: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            drifted, json.dumps(metadata), project_dir, discovered_inputs=discovered
        )

        with pytest.raises(RuntimeError, match=re.escape(test_case.expected_reason)):
            _ = wrong.start_worker(api.url, claim.bearer, (claim.run_id, claim.claim_id))

        runs_url: str = f"{api.url}/api/locations/{api.location_id}/targets/development/runs"
        location_headers: dict[str, str] = {**bearer_headers(api.bearer)}
        with urlopen(Request(runs_url, headers=location_headers), timeout=5) as response:
            run: dict[str, Any] = json.load(response)["runs"][0]
        assert (run["status"], run["status_reason"]) == (
            "failed",
            "Couldn't run: the run process's project differs from the snapshot this run pinned "
            f"({test_case.expected_reason}); nothing ran",
        )


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a queued run records itself in the runs table as the CLI does, with the server run "
            "and who queued it",
            "SELECT 5 AS amount",
            "SELECT phase, command, orchestration_run_id IS NOT NULL, sqlbuild_user, attempt, "
            "retry_of_run_id, status FROM main._sqlbuild_runs ORDER BY recorded_at, phase DESC",
            "success",
            [
                ("started", "build", True, "local-control-store-owner", 1, None, None),
                ("finished", "build", True, "local-control-store-owner", 1, None, "succeeded"),
            ],
        ),
        WorkerExecutionTestCase(
            "successful model writes actual rows",
            "WITH source(value) AS (VALUES ('23')) SELECT CAST(value AS BIGINT) AS amount FROM source",
            "SELECT amount FROM orders",
            "success",
            [(23,)],
        ),
        WorkerExecutionTestCase(
            "a scheduled build loads the managed source its model reads",
            'SELECT CAST(order_id AS BIGINT) AS amount FROM __source("raw_orders")',
            "SELECT amount FROM orders",
            "success",
            [(1,)],
            files={
                "sql/sources/orders.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/managed_orders.yml"
                ).read_text(),
                **node_module_files(
                    "python/nodes/loaders/orders.py",
                    Path(
                        "benchmarks/duckshop/edge_cases/orchestration/orders_loader.py"
                    ).read_text(),
                ),
            },
        ),
        WorkerExecutionTestCase(
            "a platform sensor catches up retained events through a real worker",
            "SELECT 47 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(47,)],
            expected_origin="sensor",
            default_job_files={},
            files={
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
                ),
                "orchestration/sensors/health_orders_sensor.py": (
                    "from sqlbuild.orchestration import PlatformEventKind, RunRequest, platform_event, sensor\n"
                    "@sensor(description='Refresh on platform heartbeat.', "
                    "when=platform_event(kinds=[PlatformEventKind.HEARTBEAT]), minimum_interval_seconds=60)\n"
                    "def health_orders_sensor(ctx):\n    return RunRequest(job='annual_orders_job')\n"
                ),
            },
        ),
        WorkerExecutionTestCase(
            "authored variables and reload use ordinary build argument conversion",
            "SELECT @@batch AS amount",
            "SELECT amount FROM orders",
            "success",
            [(23,)],
            files={
                "sqlbuild_project.toml": (
                    'name = "orders"\nadapter = "duckdb"\n[vars]\nbatch = 3\n'
                    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                    '[targets.development]\nschema = "main"\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders"\n'
                    "\n"
                    "[settings]\n"
                    "vars = { batch = 23 }\n"
                    "reload = true\n"
                    "run_tests = false\n"
                ),
            },
            expected_compiles_again=True,
        ),
        WorkerExecutionTestCase(
            "a job with SQL validation off compiles again instead of reusing the verified compile",
            "SELECT 47 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(47,)],
            files={
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders"\n'
                    "\n"
                    "[settings]\n"
                    "no_sql_validation = true\n"
                ),
            },
            expected_compiles_again=True,
        ),
        WorkerExecutionTestCase(
            "a job with the compile cache off compiles again instead of reusing the verified compile",
            "SELECT 47 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(47,)],
            files={
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders."\n'
                    'select = "orders"\n'
                    "\n"
                    "[settings]\n"
                    "no_cache = true\n"
                ),
            },
            expected_compiles_again=True,
        ),
        WorkerExecutionTestCase(
            "a selected upstream source succeeds once the build returns",
            'SELECT order_id AS amount FROM __source("raw_orders")',
            "SELECT amount FROM orders",
            "success",
            [(23,)],
            expected_node_count=2,
            files={
                "sql/sources/raw_orders.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/source_orders.yml"
                ).read_text(),
                **duckshop_orchestration("upstream_source_orders"),
            },
            warehouse_setup=lambda path: (
                duckdb.connect(str(path))
                .execute("CREATE TABLE raw_orders AS SELECT CAST(23 AS BIGINT) AS order_id")
                .close()
            ),
        ),
        WorkerExecutionTestCase(
            "a failed build with a selected source fails rather than partly succeeds",
            "WITH bad(value) AS (VALUES ('invalid')) "
            """SELECT CAST(value AS BIGINT) + order_id AS amount FROM __source("raw_orders") CROSS JOIN bad""",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "failed",
            [(0,)],
            expected_node_counts={"success": 1, "failed": 1},
            files={
                "sql/sources/raw_orders.yml": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/source_orders.yml"
                ).read_text(),
                **duckshop_orchestration("upstream_source_orders"),
            },
            warehouse_setup=lambda path: (
                duckdb.connect(str(path))
                .execute("CREATE TABLE raw_orders AS SELECT CAST(23 AS BIGINT) AS order_id")
                .close()
            ),
        ),
        WorkerExecutionTestCase(
            "warehouse error retains failed node evidence",
            "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS BIGINT) AS amount FROM source",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "failed",
            [(0,)],
        ),
        WorkerExecutionTestCase(
            "a worker reads provider settings from the project env file",
            'SELECT CAST(code AS BIGINT) AS amount FROM __source("raw_regions")',
            "SELECT amount FROM orders",
            "success",
            [(42,)],
            expected_node_count=2,
            files=ENV_FILE_REGION_FILES | duckshop_orchestration("upstream_loaded_orders"),
        ),
        WorkerExecutionTestCase(
            "scalar function dependency is claimed and executed",
            'SELECT __udf("order_total")(23) AS amount',
            "SELECT amount FROM orders",
            "success",
            [(46,)],
            expected_node_count=2,
            files={
                "sql/functions/sql/order_total.sql": (
                    "FUNCTION (description 'Order total.', "
                    "arguments (amount BIGINT), returns BIGINT);\nSELECT amount * 2\n"
                )
            },
        ),
        WorkerExecutionTestCase(
            "table function dependency is claimed and executed",
            'SELECT amount FROM __table_fn("order_amounts")()',
            "SELECT amount FROM orders",
            "success",
            [(31,)],
            expected_node_count=2,
            files={
                "sql/functions/sql/order_amounts.sql": (
                    "FUNCTION (description 'Order amounts.', returns table (amount BIGINT));\n"
                    "SELECT CAST(31 AS BIGINT) AS amount\n"
                )
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_scheduled_job_when_published_then_an_isolated_worker_reports_real_warehouse_results(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a scheduled run whose provider is missing secrets fails before the warehouse",
            'SELECT CAST(code AS BIGINT) AS amount FROM __source("raw_regions")',
            "",
            "failed",
            [],
            files=REGION_PROVIDER_FILES | duckshop_orchestration("upstream_loaded_orders"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_provider_missing_secrets_when_a_scheduled_run_starts_then_it_fails_before_the_warehouse(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert run["status_reason"] == (
            "Couldn't run: provider region needs WORKER_ENV_REGION_CODE, WORKER_ENV_TOKEN "
            "(missing from the location's environment and from .env); nothing ran"
        ), worker.log.read_text()
        # Its failed source says why, so the run carries no failure of its own.
        assert run["failure"] is None, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, str | None, str | None, bool]] = [
                (key, status, code, cause, started is not None)
                for key, status, code, cause, started in control.execute(
                    "SELECT node_key, status, error_code, skipped_because_of, started_at "
                    "FROM sqb_run_nodes WHERE run_id=? AND kind='node' ORDER BY node_key",
                    (run["run_id"],),
                )
            ]
        assert nodes == [
            ("model:orders", "skipped", None, "source:raw_regions", False),
            ("source:raw_regions", "failed", "D012", None, False),
        ], worker.log.read_text()
        nodes_url: str = (
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development"
            f"/runs/{run['run_id']}/nodes"
        )
        with urlopen(
            Request(nodes_url, headers={**bearer_headers(worker.api.bearer)}), timeout=5
        ) as response:
            listed: list[dict[str, Any]] = json.load(response)
        assert [(node["node_key"], node["missing_secret"]) for node in listed] == [
            ("model:orders", None),
            (
                "source:raw_regions",
                "provider region: WORKER_ENV_REGION_CODE, WORKER_ENV_TOKEN not set "
                "(missing from the location's environment and from .env)",
            ),
        ], worker.log.read_text()
        # Nothing connected: the run never opened, so never created, the DuckDB warehouse.
        assert not (worker.project / "warehouse.duckdb").exists(), worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        ClaimedLoadTestCase(
            "a tag-selected job claims its loader chain and hook-read source, not unread ones",
            "",
            "SELECT amount FROM orders",
            "success",
            [(7,)],
            files=LOADED_ORDER_FILES,
            expected_write_set=frozenset(
                {"model:orders", "source:raw_orders", "source:raw_customers", "source:raw_returns"}
            ),
        ),
        ClaimedLoadTestCase(
            "a job claims an intermediate loader no source declares",
            "",
            "SELECT amount FROM orders",
            "success",
            [(9,)],
            files=INTERMEDIATE_LOADER_FILES,
            expected_write_set=frozenset(
                {"model:orders", "source:raw_shipments", "source:stage_shipments"}
            ),
        ),
        ClaimedLoadTestCase(
            "a job reaching a managed source through + runs the source's loader",
            "",
            "SELECT amount FROM orders",
            "success",
            [(9,)],
            files=INTERMEDIATE_LOADER_FILES | {**duckshop_orchestration("upstream_loaded_orders")},
            expected_node_count=3,
            expected_write_set=frozenset(
                {"model:orders", "source:raw_shipments", "source:stage_shipments"}
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loads_when_a_worker_executes_then_the_run_claims_exactly_what_it_loads(
    test_case: ClaimedLoadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert run_write_set(worker.control_store, run["run_id"]) == test_case.expected_write_set


@pytest.mark.parametrize(
    "test_case",
    [
        UnclaimedLoadTestCase(
            "the hook-read source is loaded only when the published model claims it",
            files=LOADED_ORDER_FILES,
            store_edit=lambda control: without_loads(control, "model:orders"),
            refused_writer="source:raw_returns",
            expected_write_set=frozenset(
                {"model:orders", "source:raw_orders", "source:raw_customers"}
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_the_job_does_not_claim_when_a_worker_plans_then_the_run_is_refused(
    test_case: UnclaimedLoadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        test_case.description,
        "",
        "",
        "failed",
        [],
        files=test_case.files,
        store_edit=test_case.store_edit,
    )
    with scheduled_worker(tmp_path, monkeypatch, worker_case) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        log: str = worker.log.read_text()
        assert (run["status"], run["node_counts_json"]) == ("failed", {"not_run": 1}), log
        assert run["status_reason"] == (
            f"Couldn't run: planned writer {test_case.refused_writer} is outside the frozen run "
            "write set (E001); nothing ran"
        ), log
        # The listing names the run's reason, never the invocation's own error text.
        assert run["failure"] == {
            "phase": "planning",
            "code": "ValueError",
            "message": run["status_reason"],
            "help": None,
        }, log
        assert run_write_set(worker.control_store, run["run_id"]) == test_case.expected_write_set
    with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
        assert warehouse.execute(
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'"
        ).fetchone() == (0,)


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a worker that can't open its warehouse fails with the connection error and its advice",
            "SELECT 3 AS amount",
            "SELECT amount FROM orders",
            "failed",
            [(3,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_a_worker_cannot_open_when_a_run_fails_then_it_says_why_and_what_to_do(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        scheduled: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert scheduled["status"] == "success", worker.log.read_text()
        lock: duckdb.DuckDBPyConnection = hold_write_lock(worker.project / "warehouse.duckdb")
        try:
            run_id: str = str(uuid4())
            requested: subprocess.CompletedProcess[str] = subprocess.run(
                [
                    str(Path(sys.executable).with_name("sqb")),
                    "admin",
                    "--database-env",
                    "SQLBUILD_SCHEDULER_TEST_STORE",
                    "request-run",
                    worker.api.location_id,
                    "annual_orders_job",
                    "--target",
                    "development",
                    "--reason",
                    "Rebuild orders while the warehouse is locked",
                    "--run-id",
                    run_id,
                    "--json",
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            assert requested.returncode == 0, requested.stderr
            run: dict[str, Any] = wait_for_run(
                worker.api, worker.process, worker.log, run_id=run_id
            )
        finally:
            lock.close()
    log: str = worker.log.read_text()
    assert (run["status"], run["reason_code"]) == (test_case.expected_status, "command_failed"), log
    # The command's own error, never a node that didn't start, says why the run failed.
    assert run["status_reason"].startswith("could not connect to the duckdb warehouse: "), log
    assert "never ran" not in run["status_reason"], log
    failure: dict[str, Any] = run["failure"]
    assert failure["phase"] in {"load", "planning"}, failure
    assert failure["code"], failure
    assert (failure["message"], failure["help"]) == (
        run["status_reason"],
        "Check the connection settings of the target; `sqb debug` tests the connection.",
    ), failure


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a write lock outlasting the busy timeout during a running statement",
            Path(
                "benchmarks/duckshop/edge_cases/orchestration/local_worker_recovery.sql"
            ).read_text(),
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_busy_control_store_when_a_build_runs_then_the_scheduler_retries_and_keeps_its_outcome(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_case: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/busy_control_store.json").read_text()
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        active: dict[str, Any] = running_statement(worker)
        holder: sqlite3.Connection = sqlite3.connect(worker.control_store, isolation_level=None)
        try:
            _ = holder.execute("BEGIN IMMEDIATE")
            time.sleep(edge_case["lock_seconds"])
            assert worker.process.poll() is None, worker.log.read_text()
        finally:
            _ = holder.execute("ROLLBACK")
            holder.close()
        cancel_running_statement(worker, run_id=active["run_id"])
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert "the scheduler retries: control store: database is locked" in worker.log.read_text()
        assert worker.process.poll() is None, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "unchanged attached Python check",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            files={"python/nodes/checks/orders/checks.py": "initial"},
        ),
        WorkerExecutionTestCase(
            "attached Python check changed after publication",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "failed",
            [],
            files={"python/nodes/checks/orders/checks.py": "initial"},
            files_after_publication={"python/nodes/checks/orders/checks.py": "changed"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_attached_python_code_when_a_worker_starts_then_publication_pins_it_before_execution(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture: dict[str, str] = json.loads(
        Path(
            "benchmarks/duckshop/edge_cases/orchestration/python_execution_inputs.json"
        ).read_text()
    )
    test_case = replace(
        test_case,
        files={path: fixture[key] for path, key in test_case.files.items()},
        files_after_publication={
            path: fixture[key] for path, key in test_case.files_after_publication.items()
        },
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        runs_url: str = (
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs"
        )
        with urlopen(
            Request(
                f"{runs_url}/{run['run_id']}/nodes",
                headers={**bearer_headers(worker.api.bearer)},
            ),
            timeout=5,
        ) as response:
            nodes: list[dict[str, Any]] = json.load(response)
        assert [(node["node_key"], node["started_at"] is not None) for node in nodes] == [
            ("model:orders", test_case.expected_status == "success")
        ]
        assert (worker.project / "warehouse.duckdb").exists() == (
            test_case.expected_status == "success"
        )


@pytest.mark.parametrize(
    "test_case",
    [
        CheckExecutionTestCase(
            "passed", "SELECT 17 AS amount", "SELECT amount FROM orders", "success", [(17,)]
        ),
        CheckExecutionTestCase(
            "warned",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            expected_check_outcome="warn",
        ),
        CheckExecutionTestCase(
            "failed",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "failed",
            [(17,)],
            expected_check_outcome="failed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_attached_check_when_a_worker_executes_then_its_own_outcome_is_durable(
    test_case: CheckExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture: dict[str, str] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/attached_checks.json").read_text()
    )
    test_case = replace(
        test_case,
        files={
            **node_module_files("python/nodes/checks/orders.py", fixture[test_case.description])
        },
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert selected_nodes(worker.api, run) == ["model:orders"]
        assert run["node_counts_json"] == {"success": 1}
        with sqlite3.connect(worker.control_store) as control:
            events: list[tuple[str, str]] = control.execute(
                "SELECT event_type,payload FROM recall_events WHERE run_id=? "
                "AND event_type IN ('run_check_started','run_check_finished') "
                "ORDER BY storage_id",
                (run["run_id"],),
            ).fetchall()
        assert [(kind, json.loads(payload)["change"]["change"]) for kind, payload in events] == [
            ("run_check_started", {"kind": "check_started", "node_key": "check:orders_valid"}),
            (
                "run_check_finished",
                {
                    "kind": "check_finished",
                    "node_key": "check:orders_valid",
                    "outcome": test_case.expected_check_outcome,
                },
            ),
        ]
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "actual attached check failure starts a sensor destination",
            "SELECT 17 AS amount",
            "SELECT amount FROM inventory",
            "success",
            [(59,)],
            files={
                "python/nodes/checks/orders/checks.py": "failed",
                "orchestration/jobs/annual_orders_job.toml": "on_failure_job",
                "orchestration/jobs/refresh_inventory_job.toml": "on_failure_destination",
                "orchestration/sensors/failed_orders_sensor.py": "on_failure_sensor",
                "sql/models/inventory.sql": "inventory",
            },
        ),
        WorkerExecutionTestCase(
            "a check_event on the model reaches its attached check",
            "SELECT 17 AS amount",
            "SELECT amount FROM inventory",
            "success",
            [(59,)],
            files={
                "python/nodes/checks/orders/checks.py": "failed",
                "orchestration/jobs/annual_orders_job.toml": "on_failure_job",
                "orchestration/jobs/refresh_inventory_job.toml": "on_failure_destination",
                "orchestration/sensors/failed_orders_sensor.py": "on_check_event_sensor",
                "sql/models/inventory.sql": "inventory",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_attached_check_failure_when_a_sensor_observes_it_then_its_destination_executes(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture: dict[str, str] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/attached_checks.json").read_text()
    )
    test_case = replace(
        test_case, files={path: fixture[key] for path, key in test_case.files.items()}
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        source: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert source["status"] == "failed", worker.log.read_text()
        destination: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="refresh_inventory_job"
        )
        assert destination["status"] == test_case.expected_status, worker.log.read_text()
        assert selected_nodes(worker.api, destination) == ["model:inventory"]
        with sqlite3.connect(worker.control_store) as control:
            generations: dict[str, int] = dict(
                control.execute("SELECT snapshot_id, generation FROM sqb_snapshots").fetchall()
            )
        # The serving location that runs the sensor's function republishes the same code.
        assert generations[destination["snapshot_id"]] >= generations[source["snapshot_id"]]
        assert selected_nodes(worker.api, source) == ["model:orders"]
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "cancelling active attached-check SQL cannot set failure health",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "cancelled",
            [(17,)],
            files={
                "python/nodes/checks/orders/checks.py": "cancelled",
                "orchestration/jobs/annual_orders_job.toml": "on_failure_job",
                "orchestration/jobs/refresh_inventory_job.toml": "on_failure_destination",
                "orchestration/sensors/failed_orders_sensor.py": "on_failure_sensor",
                "sql/models/inventory.sql": "inventory",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_attached_check_query_when_cancelled_then_it_cannot_trigger_failure_health(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture: dict[str, str] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/attached_checks.json").read_text()
    )
    test_case = replace(
        test_case, files={path: fixture[key] for path, key in test_case.files.items()}
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        cancel_running_statement(worker, job_key="annual_orders_job")
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            outcomes: list[tuple[str]] = control.execute(
                "SELECT payload -> 'change' -> 'change' ->> 'outcome' "
                "FROM recall_events WHERE run_id=? AND event_type='run_check_finished'",
                (run["run_id"],),
            ).fetchall()
            assert outcomes == [("cancelled",)]
            due_query: str = (
                "SELECT s.next_due_at FROM sqb_trigger_state s "
                "JOIN sqb_triggers t ON t.trigger_id=s.trigger_id "
                "WHERE t.name='failed_orders_sensor'"
            )
            # A scan with no matching event moves the next due time on; two mean one started after the outcome.
            seen: set[str] = {control.execute(due_query).fetchone()[0]}
            deadline: float = time.monotonic() + 15
            while len(seen) < 3:
                assert worker.process.poll() is None, worker.log.read_text()
                assert time.monotonic() < deadline, worker.log.read_text()
                seen.add(control.execute(due_query).fetchone()[0])
                time.sleep(0.02)
            assert control.execute(
                "SELECT count(*) FROM sqb_sensor_evaluation_events"
            ).fetchone() == (0,), "a cancelled check is no event, so no tick is recorded"
            assert control.execute("SELECT count(*) FROM sqb_run_requests").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE job_key='refresh_inventory'"
            ).fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "group completion starts a real sensor worker",
            "SELECT 59 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(59,)],
            expected_origin="sensor",
            default_job_files={},
            queued=("source_job_group",),
            files={
                "orchestration/jobs/source_orders_job.toml": (
                    'name = "source_orders_job"\ndescription = "Source orders."\nselect = "orders"\n'
                ),
                "orchestration/job_groups/source_job_group.toml": (
                    'name = "source_job_group"\n'
                    'description = "Source group."\n'
                    'jobs = ["source_orders_job"]\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Refresh orders."\n'
                    'select = "orders"\n'
                    "\n[settings]\nreload = true\n"
                ),
                "orchestration/sensors/on_group_sensor.py": (
                    "from sqlbuild.orchestration import RunEventKind, RunRequest, run_event, sensor\n"
                    "@sensor(description='Refresh after group completion.', "
                    "when=run_event(job='source_job_group', kinds=[RunEventKind.COMPLETED, RunEventKind.SUCCESS], executed_successfully=('orders',)), "
                    "minimum_interval_seconds=1)\n"
                    "def on_group_sensor(ctx):\n    return RunRequest(job='annual_orders_job')\n"
                ),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_real_group_completion_when_a_run_sensor_matches_then_one_destination_worker_executes(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        destination: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert destination["status"] == test_case.expected_status, worker.log.read_text()
        result: dict[str, Any] = worker_result(worker, test_case)
        assert result["run_id"] == destination["run_id"]
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT run_key,run_id FROM sqb_run_requests").fetchall() == [
                (
                    "run:"
                    + control.execute(
                        "SELECT run_id FROM sqb_runs WHERE job_key='source_job_group'"
                    ).fetchone()[0]
                    + ":annual_orders_job",
                    destination["run_id"],
                )
            ]
            assert control.execute(
                "SELECT job_key,status FROM sqb_runs ORDER BY job_key"
            ).fetchall() == [
                ("annual_orders_job", "success"),
                ("source_job_group", "success"),
                ("source_orders_job", "success"),
            ]


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "group child node sensor",
            "SELECT 67 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(67,)],
            expected_origin="sensor",
            default_job_files={},
            queued=("source_job_group",),
            files={
                "sql/models/stg_orders.sql": "MODEL (description 'Staging orders.');\nSELECT 71 AS amount\n",
                "orchestration/jobs/source_orders_job.toml": (
                    'name = "source_orders_job"\ndescription = "Source orders."\nselect = "orders"\n'
                ),
                "orchestration/job_groups/source_job_group.toml": (
                    'name = "source_job_group"\n'
                    'description = "Source group."\n'
                    'jobs = ["source_orders_job"]\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Refresh staging."\n'
                    'select = "stg_orders"\n'
                    "\n[settings]\nreload = true\n"
                ),
                "orchestration/sensors/on_node_sensor.py": (
                    "from sqlbuild.orchestration import NodeEventKind, RunRequest, node_event, sensor\n"
                    "@sensor(description='React to actual orders rebuilds.', "
                    "when=node_event(select='orders', kinds=[NodeEventKind.SUCCESS]), minimum_interval_seconds=1)\n"
                    "def on_node_sensor(ctx):\n    return RunRequest(job='annual_orders_job')\n"
                ),
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_real_group_child_rebuild_when_a_node_sensor_matches_then_only_the_child_finish_queues_a_worker(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        destination: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert destination["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT job_key,status FROM sqb_runs ORDER BY job_key"
            ).fetchall() == [
                ("annual_orders_job", "success"),
                ("source_job_group", "success"),
                ("source_orders_job", "success"),
            ]
            assert control.execute(
                "SELECT q.run_key,q.run_id FROM sqb_run_requests q"
            ).fetchall() == [
                (
                    "node:"
                    + control.execute(
                        "SELECT run_id FROM sqb_runs WHERE job_key='source_orders_job'"
                    ).fetchone()[0]
                    + ":model:orders:annual_orders_job",
                    destination["run_id"],
                )
            ]
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        MemberCancelTestCase(
            f"{name}, {mode} members, a {stage} member cancelled "
            + ("by a person" if via == "api" else "by an admin and refunds fails"),
            backend,
            mode,
            stage,
            via,
            refunds_sql=(
                "SELECT 5 AS amount" if via == "api" else "SELECT CAST('x' AS INTEGER) AS amount"
            ),
            expected_members=(
                MEMBER_CANCEL_OUTCOMES[mode, stage][0]
                if via == "api"
                else CANCEL_WITH_FAILED_REFUNDS
            ),
            expected_cancel=(
                "orders-admin" if via == "api" else "local-control-store-owner",
                MEMBER_CANCEL_REASON,
            ),
            expected_skip_reasons=MEMBER_CANCEL_OUTCOMES[mode, stage][1] if via == "api" else [],
            expected_group=(
                "cancelled" if via == "api" else "failed",
                member_cancel_group_reason(
                    (
                        {"running": STAGING_CANCEL, "queued": MARTS_CANCEL}[stage]
                        if via == "api"
                        else STAGING_CANCEL.replace("orders-admin", "local-control-store-owner")
                    ).replace(" was cancelled", " cancelled"),
                    (
                        MEMBER_CANCEL_OUTCOMES[mode, stage][0]
                        if via == "api"
                        else CANCEL_WITH_FAILED_REFUNDS
                    ),
                    MEMBER_CANCEL_OUTCOMES[mode, stage][1] if via == "api" else [],
                ),
            ),
            expected_alerts=[] if via == "api" else ["annual_orders_job_group", "refunds_job"],
            expected_refusal=(
                400,
                f"refunds_job already ended {'success' if via == 'api' else 'failed'}; only a "
                "queued or running member can be cancelled",
            ),
        )
        for (name, backend), (mode, stage, via) in product(
            (("SQLite", "sqlite"), ("PostgreSQL", "postgres")),
            (
                ("partial", "running", "api"),
                ("partial", "queued", "api"),
                ("skip", "running", "api"),
                ("skip", "queued", "api"),
                ("run", "running", "api"),
                ("run", "queued", "api"),
                ("run", "running", "cli"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_running_group_when_one_member_is_cancelled_then_what_reads_it_skips_and_only_a_failure_fails_the_group(
    test_case: MemberCancelTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with member_cancel_group(tmp_path, monkeypatch, test_case) as group:
        cancel_member(group, test_case)
        open_gate(group.gate)
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == test_case.expected_group[0] and re.fullmatch(
            test_case.expected_group[1], ended["status_reason"]
        ), (ended["status_reason"], member_outcomes(group), group.worker.log.read_text())
        assert member_outcomes(group) == test_case.expected_members
        assert (
            member_cancel_record(group, CANCELLED_MEMBER[test_case.stage])
            == test_case.expected_cancel
        )
        assert skipped_member_reasons(group) == test_case.expected_skip_reasons
        assert run_failure_alerts(group.database) == test_case.expected_alerts
        assert member_cancel_response(group, "refunds_job") == test_case.expected_refusal


@pytest.mark.parametrize(
    "test_case",
    [
        CancelRetryTestCase(
            f"{name}, {mode} members, a cancelled member retried while its group runs",
            backend,
            mode,
            expected_marts=[("cancelled", False), ("success", True)],
            expected_report=[("success", False)],
        )
        for (name, backend), mode in product(
            (("SQLite", "sqlite"), ("PostgreSQL", "postgres")), ("partial", "skip", "run")
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_cancelled_member_when_retried_inside_its_group_then_what_reads_it_waits_and_builds(
    test_case: CancelRetryTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with member_cancel_group(tmp_path, monkeypatch, test_case) as group:
        assert member_cancel_response(group, "marts_job") == (200, {"applied": True})
        assert retry_cancelled_member(group, "marts_job") == {"applied": True}
        open_gate(group.gate)
        ended: dict[str, Any] = wait_for_run(
            group.worker.api, group.worker.process, group.worker.log, run_id=group.group_id
        )
        assert ended["status"] == "success", (member_outcomes(group), group.worker.log.read_text())
        assert member_attempts(group.database, "marts_job") == test_case.expected_marts
        assert member_attempts(group.database, "report_job") == test_case.expected_report
        assert run_failure_alerts(group.database) == []


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "cancellation stops an active warehouse statement",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_executing_scheduled_worker_when_cancelled_then_the_statement_stops_before_claim_release(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        cancel_running_statement(worker)
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a rejected start report stops the run at concurrency 2",
            "SELECT count(*) AS amount FROM range(500000000) t(value) WHERE value % 7 = 0",
            "SELECT table_name FROM duckdb_tables() "
            "WHERE table_name IN ('refunds', 'returns') ORDER BY table_name",
            "failed",
            [],
            files={
                "sqlbuild_project.toml": (
                    'name = "orders"\nadapter = "duckdb"\n'
                    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                    '[targets.development]\nschema = "main"\nconcurrency = 2\n'
                ),
                "sql/models/refunds.sql": (
                    "MODEL (description 'Refunds.', materialized table);\nSELECT 2 AS amount\n"
                ),
                "sql/models/returns.sql": (
                    "MODEL (description 'Returns.', materialized table);\n"
                    'SELECT amount FROM __ref("orders")\n'
                ),
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders, refunds and returns."\n'
                    'select = "orders refunds returns"\n'
                ),
            },
            store_setup=(
                "CREATE TRIGGER test_reject_refunds_start BEFORE UPDATE OF started_at "
                "ON sqb_run_nodes WHEN NEW.node_key = 'model:refunds' "
                "AND NEW.started_at IS NOT NULL BEGIN "
                "SELECT RAISE(ABORT, 'synthetic rejection of the refunds start'); END;\n"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_rejected_node_report_when_concurrent_then_the_run_stops_before_later_nodes(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert "refused it: API rejected the request with HTTP 500" in run["status_reason"], run
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, bool]] = control.execute(
                "SELECT node_key, status, started_at IS NOT NULL FROM sqb_run_nodes "
                "WHERE run_id=? AND kind='node' ORDER BY node_key",
                (run["run_id"],),
            ).fetchall()
        assert ("model:returns", "not_run", False) in nodes, (nodes, worker.log.read_text())
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "parent cancellation interrupts its active child and cancels its waiting child",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name IN ('orders','totals')",
            "cancelled",
            [(0,)],
            files={
                "sql/models/totals.sql": (
                    "MODEL (description 'Downstream totals.', materialized table);\n"
                    'SELECT amount FROM __ref("orders")\n'
                ),
                "orchestration/jobs/long_orders_job.toml": (
                    'name = "long_orders_job"\ndescription = "Long query."\nselect = "orders"\n'
                ),
                "orchestration/jobs/waiting_totals_job.toml": (
                    'name = "waiting_totals_job"\n'
                    'description = "Waiting query."\n'
                    'select = "totals"\n'
                ),
                "orchestration/job_groups/annual_orders_job_group.toml": (
                    'name = "annual_orders_job_group"\n'
                    'description = "Cancellable group."\n'
                    'jobs = ["waiting_totals_job", "long_orders_job"]\n'
                ),
            },
            default_job_files={},
            queued=("annual_orders_job_group",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_executing_group_when_parent_cancelled_then_all_children_stop_before_parent_completion(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        parent: dict[str, Any] = wait_for_run(
            worker.api,
            worker.process,
            worker.log,
            pending=frozenset({"queued"}),
            job_key="annual_orders_job_group",
        )
        assert parent["status"] == "running", worker.log.read_text()
        cancel_running_statement(worker, job_key="long_orders_job", run_id=parent["run_id"])
        completed: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        assert completed["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT job_key, status FROM sqb_runs WHERE root_run_id=? ORDER BY job_key",
                (parent["run_id"],),
            ).fetchall() == [
                ("annual_orders_job_group", "cancelled"),
                ("long_orders_job", "cancelled"),
                ("waiting_totals_job", "cancelled"),
            ]
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE parent_run_id=? AND ended_at>?",
                (parent["run_id"], completed["ended_at"]),
            ).fetchone() == (0,)
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL AND root_run_id=?",
                (parent["run_id"],),
            ).fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "credential failure after a committed claim",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            store_setup=(
                "CREATE TRIGGER reject_run_token BEFORE INSERT ON sqb_access_tokens "
                "WHEN NEW.run_id IS NOT NULL "
                "BEGIN SELECT RAISE(ABORT, 'synthetic run credential failure'); END;"
            ),
        ),
        WorkerExecutionTestCase(
            "launch publication failure after a committed claim",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            store_setup=(
                "CREATE TRIGGER reject_launch BEFORE UPDATE OF status ON sqb_runs "
                "WHEN NEW.status = 'launched' "
                "BEGIN SELECT RAISE(ABORT, 'synthetic launch publication failure'); END;"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_committed_claim_when_launch_preparation_fails_then_unstarted_work_is_terminal_and_unreserved(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        assert worker.process.wait(timeout=15) != 0, worker.log.read_text()
        request: Request = Request(
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs",
            headers={**bearer_headers(worker.api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            runs: list[dict[str, Any]] = json.load(response)["runs"]
        assert len(runs) == 1
        assert runs[0]["status"] == test_case.expected_status, worker.log.read_text()
        assert runs[0]["node_counts_json"] == {"not_run": 1}
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute("SELECT count(*) FROM sqb_concurrency_slots").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL"
            ).fetchone() == (0,)
        assert not (worker.project / "warehouse.duckdb").exists()
        assert "Run process launched for run" not in worker.log.read_text()


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "failed terminal publication keeps the owner alive until recovery",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            store_setup=(
                "CREATE TRIGGER reject_run_token BEFORE INSERT ON sqb_access_tokens "
                "WHEN NEW.run_id IS NOT NULL "
                "BEGIN SELECT RAISE(ABORT, 'synthetic run credential failure'); END;"
                "CREATE TRIGGER reject_terminal BEFORE UPDATE OF status ON sqb_runs "
                "WHEN NEW.status = 'failed' "
                "BEGIN SELECT RAISE(ABORT, 'synthetic terminal publication failure'); END;"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_stopped_worker_when_terminal_publication_fails_then_shutdown_retains_and_retries_its_claim(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        wait_for_log(worker.process, worker.log, "Retrying run process shutdown publication")
        assert worker.process.poll() is None, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (1,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL"
            ).fetchone() == (1,)
            _ = control.execute("DROP TRIGGER reject_terminal")
        assert worker.process.wait(timeout=10) != 0, worker.log.read_text()
        request: Request = Request(
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs",
            headers={**bearer_headers(worker.api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            runs: list[dict[str, Any]] = json.load(response)["runs"]
        assert len(runs) == 1
        assert runs[0]["status"] == test_case.expected_status
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL"
            ).fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM recall_events WHERE event_type='run_terminated'"
            ).fetchone() == (1,)


@pytest.mark.skipif(os.name != "posix", reason="POSIX TERM/KILL escalation")
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "uncooperative child is reaped after a lease-preserving hard kill",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            launcher="uncooperative",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_uncooperative_worker_when_scheduler_stops_then_the_fence_and_claims_survive_until_reaping(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        pid: int = uncooperative_worker_pid(worker)
        worker.process.send_signal(signal.SIGTERM)
        time.sleep(32)
        assert worker.process.poll() is None, worker.log.read_text()
        os.kill(pid, 0)
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (1,)
            assert control.execute(
                "SELECT julianday(expires_at) > julianday('now') FROM sqb_scheduler_lease"
            ).fetchone() == (1,)
        assert worker.process.wait(timeout=40) == 0, worker.log.read_text()
        with pytest.raises(ProcessLookupError):
            os.kill(pid, 0)
        request: Request = Request(
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs",
            headers={**bearer_headers(worker.api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            runs: list[dict[str, Any]] = json.load(response)["runs"]
        assert len(runs) == 1
        assert runs[0]["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL"
            ).fetchone() == (0,)
            assert control.execute(
                "SELECT json_extract(payload, '$.change.change.exit_code') FROM recall_events "
                "WHERE event_type='run_terminated'"
            ).fetchone() == (137,)


@pytest.mark.skipif(os.name != "posix", reason="POSIX signals and process groups")
@pytest.mark.parametrize(
    "test_case",
    [
        ForcedWorkerStopTestCase(
            "SIGINT during the shutdown SIGTERM began kills the worker's group at once",
            signal.SIGTERM,
            signal.SIGINT,
            0,
            137,
        ),
        ForcedWorkerStopTestCase(
            "Ctrl+C twice does the same",
            signal.SIGINT,
            signal.SIGINT,
            0,
            137,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_uncooperative_worker_when_the_scheduler_is_signalled_twice_then_it_is_killed_at_once(
    test_case: ForcedWorkerStopTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        "a worker that ignores SIGTERM",
        "SELECT 23 AS amount",
        "",
        "failed",
        [],
        launcher="uncooperative",
    )
    with scheduled_worker(tmp_path, monkeypatch, execution) as worker:
        pid: int = uncooperative_worker_pid(worker)
        worker.process.send_signal(test_case.first)
        time.sleep(1)
        assert worker.process.poll() is None, worker.log.read_text()
        forced_at: float = time.monotonic()
        worker.process.send_signal(test_case.second)
        exit_code: int = worker.process.wait(timeout=20)
        stopped_in: float = time.monotonic() - forced_at
        with pytest.raises(ProcessLookupError):
            os.kill(pid, 0)
        with sqlite3.connect(worker.control_store) as control:
            claims: tuple[int] = control.execute("SELECT count(*) FROM sqb_write_claims").fetchone()
            worker_exit: tuple[int] = control.execute(
                "SELECT json_extract(payload, '$.change.change.exit_code') FROM recall_events "
                "WHERE event_type='run_terminated'"
            ).fetchone()
        log: str = worker.log.read_text()

    assert exit_code == test_case.expected_exit_code, log
    assert stopped_in < 10, f"{stopped_in:.2f}s\n{log}"
    assert claims == (0,), log
    assert worker_exit == (test_case.expected_worker_exit_code,), log


@pytest.mark.skipif(os.name != "posix", reason="POSIX signals and process groups")
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerHangUpTestCase(
            "the hang-up a closed terminal sends stops the scheduler and its worker as SIGTERM does",
            0,
            "failed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_running_build_when_the_scheduler_hangs_up_then_its_worker_is_stopped_and_released(
    test_case: WorkerHangUpTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        "an endless build",
        Path("benchmarks/duckshop/edge_cases/orchestration/local_worker_recovery.sql").read_text(),
        "",
        "failed",
        [],
    )
    with scheduled_worker(tmp_path, monkeypatch, execution) as worker:
        active: dict[str, Any] = running_statement(worker)
        worker.process.send_signal(signal.SIGHUP)
        exit_code: int = worker.process.wait(timeout=60)
        left: list[str] = processes_naming(worker.project)
        with sqlite3.connect(worker.control_store) as control:
            status: tuple[str] = control.execute(
                "SELECT status FROM sqb_runs WHERE run_id=?", (active["run_id"],)
            ).fetchone()
            claims: tuple[int] = control.execute("SELECT count(*) FROM sqb_write_claims").fetchone()
        log: str = worker.log.read_text()

    assert exit_code == test_case.expected_exit_code, log
    assert left == [], log
    assert status == (test_case.expected_status,), log
    assert claims == (0,), log


@pytest.mark.parametrize(
    "test_case",
    [
        ProviderSecretsHealthTestCase(
            description="a provider the target doesn't allow to miss secrets is a health problem",
            allowed=(),
            expected_missing=2,
            expected_allowed=False,
            expected_output_fragments=(
                "runs that use them stop before the warehouse: "
                "region WORKER_ENV_TOKEN, region WORKER_ENV_REGION_CODE",
                "in the environment the location (or sqb dev) was started with, then restart it.",
            ),
            unexpected_output_fragments=(),
        ),
        ProviderSecretsHealthTestCase(
            description="a provider the target allows to miss secrets is reported but no problem",
            allowed=("region",),
            expected_missing=0,
            expected_allowed=True,
            expected_output_fragments=(),
            unexpected_output_fragments=("stop before the warehouse",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_provider_missing_secrets_when_a_location_publishes_then_its_health_names_them(
    test_case: ProviderSecretsHealthTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    allowed: str = "".join(f'"{name}"' for name in test_case.allowed)
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                f'[targets.development]\nschema = "main"\nallow_missing_secrets = [{allowed}]\n'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\n"
                'SELECT CAST(code AS BIGINT) AS amount FROM __source("raw_regions")\n'
            ),
        }
        | REGION_PROVIDER_FILES,
    )

    health, log = provider_secrets_health(tmp_path, project)

    assert health["missing"] == test_case.expected_missing, log
    assert health["providers"] == [
        {
            "provider": "region",
            "path": "python/providers/region.py",
            "settings": [
                {"field": "token", "variable": "WORKER_ENV_TOKEN", "line": 7},
                {"field": "code", "variable": "WORKER_ENV_REGION_CODE", "line": 8},
            ],
            "nodes": ["loader:raw_regions", "source:raw_regions"],
            "allowed": test_case.expected_allowed,
        }
    ], log
    for fragment in test_case.expected_output_fragments:
        assert fragment in log, log
    for fragment in test_case.unexpected_output_fragments:
        assert fragment not in log, log


FAILING_SINK_PROJECT_FILES: dict[str, str] = {
    **SINK_PROJECT_FILES,
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table,\n"
        "  sinks ((to serving, table orders, write_strategy replace)));\n"
        "SELECT CAST(error('boom') AS INTEGER) AS amount\n"
    ),
}
FRESHNESS_SOURCES: str = (
    "sources:\n  - name: raw_orders\n    description: Raw orders\n"
    "    schema: main\n    table: raw_orders\n    freshness:\n"
    "      column: loaded_at\n    columns:\n"
    "      - name: loaded_at\n        type: TIMESTAMP\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerReportTestCase(
            "a build prints its human output and no JSON report",
            WorkerExecutionTestCase(
                "a scheduled build",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
            ),
            ["build", "--select", "orders"],
            "success",
            [("model:orders", "success")],
            "Completed successfully",
            frozenset(
                {
                    "invocation_started",
                    "invocation_completed",
                    "run_started",
                    "operation_started",
                    "operation_completed",
                }
            ),
        ),
        WorkerReportTestCase(
            "a failing build prints its failure and no JSON report",
            WorkerExecutionTestCase(
                "a failing scheduled build",
                "SELECT CAST(error('boom') AS INTEGER) AS amount",
                "SELECT count(*) FROM information_schema.tables WHERE table_name = 'orders'",
                "failed",
                [(0,)],
            ),
            ["build", "--select", "orders"],
            "failed",
            [("model:orders", "failed")],
            "FAIL=1",
            frozenset(
                {
                    "invocation_started",
                    "invocation_failed",
                    "run_started",
                    "operation_started",
                    "resource_attempt_failed",
                }
            ),
        ),
        WorkerReportTestCase(
            "a person's run naming a sink whose model fails still refuses the sink",
            WorkerExecutionTestCase(
                "a failing scheduled build of a model with a sink",
                "SELECT CAST(error('boom') AS INTEGER) AS amount",
                "SELECT count(*) FROM information_schema.tables WHERE table_name = 'orders'",
                "failed",
                [(0,)],
                files=FAILING_SINK_PROJECT_FILES,
                expected_node_counts={"failed": 1, "skipped": 1},
            ),
            ["build", "--select", "+sink:orders.serving"],
            "failed",
            [("model:orders", "failed"), ("sink:orders.serving", "failed")],
            "[N014] sink orders.serving was selected, but orders wasn't built",
            frozenset({"invocation_started", "invocation_failed", "run_started"}),
        ),
        WorkerReportTestCase(
            "a person's build of a model leaving out its sink doesn't run the sink",
            WorkerExecutionTestCase(
                "a scheduled build of a model with a sink",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files=SINK_PROJECT_FILES,
                expected_node_counts={"success": 2},
            ),
            ["build", "--select", "orders", "--exclude", "sink:orders.serving"],
            "success",
            [("model:orders", "success")],
            "PASS=1",
            frozenset({"invocation_started", "invocation_completed"}),
        ),
        WorkerReportTestCase(
            "a person's build of a job whose model fails skips the sink the job didn't name",
            WorkerExecutionTestCase(
                "a scheduled build of a failing model with a sink",
                "SELECT 23 AS amount",
                "SELECT count(*) FROM information_schema.tables WHERE table_name = 'orders'",
                "failed",
                [(0,)],
                files=FAILING_SINK_PROJECT_FILES,
                expected_node_counts={"failed": 1, "skipped": 1},
            ),
            ["build", "--select", "job:annual_orders_job"],
            "failed",
            [("model:orders", "failed"), ("sink:orders.serving", "skipped")],
            "FAIL=1",
            frozenset({"invocation_started", "invocation_failed"}),
        ),
        WorkerReportTestCase(
            "a freshness run prints its results and no JSON report",
            WorkerExecutionTestCase(
                "a scheduled build, then freshness",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files={"sql/sources/raw.yml": FRESHNESS_SOURCES},
            ),
            ["freshness", "--select", "raw_orders"],
            "success",
            [("source:raw_orders", "success")],
            "OBSERVED=1",
            frozenset({"invocation_started", "invocation_completed"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_run_when_its_output_is_captured_then_it_holds_no_json_report(
    test_case: WorkerReportTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQB_TEST_SINK_ROOT", str(tmp_path / "delivered"))
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.execution,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        _ = worker_result(worker, test_case.execution)
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            _ = warehouse.execute("CREATE TABLE raw_orders AS SELECT now() AS loaded_at")
        run: dict[str, Any] = launch_adhoc(worker, test_case.adhoc)
        printed, events = worker_printed(worker.control_store, run["run_id"])
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str]] = control.execute(
                "SELECT node_key, status FROM sqb_run_nodes WHERE run_id=? ORDER BY node_key",
                (run["run_id"],),
            ).fetchall()
    assert run["status"] == test_case.expected_status, printed
    assert nodes == test_case.expected_nodes, nodes
    assert test_case.expected_recall_events <= events, sorted(events)
    assert test_case.expected_results in printed, printed
    assert "{" not in [line.strip() for line in printed.splitlines()], printed


@pytest.mark.parametrize(
    "test_case",
    [
        NamedJobsSinkTestCase(
            description="the second of two named jobs names a sink whose model fails",
            adhoc=["build", "--select", "job:customers_job", "job:serving_job"],
            expected_nodes=[
                ("customers_job", "model:customers", "success"),
                ("serving_job", "model:orders", "failed"),
                ("serving_job", "sink:orders.serving", "failed"),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_naming_two_jobs_when_the_second_names_a_sink_whose_model_fails_then_its_member_refuses_the_sink(
    test_case: NamedJobsSinkTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQB_TEST_SINK_ROOT", str(tmp_path / "delivered"))
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        "a failing scheduled build of a model with a sink",
        "SELECT CAST(error('boom') AS INTEGER) AS amount",
        "SELECT count(*) FROM information_schema.tables WHERE table_name = 'orders'",
        "failed",
        [(0,)],
        files={
            **FAILING_SINK_PROJECT_FILES,
            "sql/models/customers.sql": (
                "MODEL (description 'Customers.', materialized table);\nSELECT 1 AS customer_id\n"
            ),
            "orchestration/jobs/customers_job.toml": (
                'name = "customers_job"\ndescription = "Build customers."\nselect = "customers"\n'
            ),
            "orchestration/jobs/serving_job.toml": (
                'name = "serving_job"\ndescription = "Serve orders."\n'
                'select = "+sink:orders.serving"\n'
            ),
        },
        expected_node_counts={"failed": 1, "skipped": 1},
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        execution,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        _ = worker_result(worker, execution)
        run: dict[str, Any] = launch_adhoc(worker, test_case.adhoc)
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, str]] = control.execute(
                "SELECT r.job_key, n.node_key, n.status FROM sqb_run_nodes n "
                "JOIN sqb_runs r ON r.run_id=n.run_id WHERE r.parent_run_id=? AND n.kind='node' "
                "ORDER BY r.job_key, n.node_key",
                (run["run_id"],),
            ).fetchall()
    assert nodes == test_case.expected_nodes, (nodes, worker.log.read_text())


NODE_RESULT_FILES: dict[str, str] = {
    **node_module_files(
        "python/nodes/loaders/node_results.py",
        (
            "from sqlbuild.compiler.python_nodes.types import SkipMode\n"
            "from sqlbuild.loaders import loader\n\n\n"
            "@loader\n"
            "def raw_gate(ctx):\n"
            '    """A gate that stays closed."""\n'
            '    return ctx.skip(reason="gate closed", mode=SkipMode.HARD)\n\n\n'
            "@loader(write_strategy='replace', depends_on=[raw_gate])\n"
            "def raw_gated(ctx):\n"
            '    """Rows behind the gate."""\n'
            '    return [{"gated_id": 1}]\n\n\n'
            "@loader(write_strategy='replace')\n"
            "def raw_events(ctx):\n"
            '    """Three events."""\n'
            '    return [{"event_id": event_id} for event_id in range(3)]\n'
        ),
    ),
    "sql/sources/raw.yml": (
        "sources:\n"
        "  - name: raw_gated\n    description: Gated rows.\n    managed: true\n"
        "  - name: raw_events\n    description: Events.\n    managed: true\n"
    ),
    "sql/models/events.sql": (
        "MODEL (description 'Events.', materialized table);\n"
        'SELECT event_id FROM __source("raw_events")\n'
    ),
    "sql/models/event_view.sql": (
        "MODEL (description 'Events as a view.', materialized view);\n"
        'SELECT event_id FROM __ref("events")\n'
    ),
    "sql/models/gated.sql": (
        "MODEL (description 'Gated rows.', materialized table);\n"
        'SELECT gated_id FROM __source("raw_gated")\n'
    ),
    "orchestration/jobs/annual_orders_job.toml": (
        'name = "annual_orders_job"\n'
        'description = "Build orders."\n'
        'select = "+orders +event_view +gated"\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        NodeResultsTestCase(
            "rebuilt tables report their rows and a hard skip names itself to what it blocks",
            "SELECT 11 AS amount",
            "SELECT count(*) FROM events",
            "success",
            [(3,)],
            files=NODE_RESULT_FILES,
            expected_node_results=[
                ("model:event_view", "success", None, None, None, None),
                ("model:events", "success", None, 3, None, None),
                ("model:gated", "skipped", None, None, None, "source:raw_gate"),
                ("model:orders", "success", None, 1, None, None),
                ("source:raw_events", "success", 3, None, 3, None),
                ("source:raw_gate", "skipped", 0, None, None, None),
                ("source:raw_gated", "skipped", 0, None, None, "source:raw_gate"),
            ],
        ),
        NodeResultsTestCase(
            "a selected source, loaded by its loader before the SQL, reports the rows it wrote",
            "SELECT 11 AS amount",
            "",
            "success",
            [],
            files=NODE_RESULT_FILES
            | {
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\n'
                    'description = "Build orders and load events."\n'
                    'select = "orders source:raw_events"\n'
                ),
            },
            expected_node_results=[
                ("model:orders", "success", None, 1, None, None),
                ("source:raw_events", "success", 3, None, 3, None),
            ],
        ),
        NodeResultsTestCase(
            "a worker that cannot import the project leaves every node not run",
            "SELECT 11 AS amount",
            "",
            "failed",
            [],
            files=NODE_RESULT_FILES
            | {
                "python/nodes/broken.py": (
                    "import os\n"
                    "if 'SQLBUILD_RUN_TOKEN' in os.environ:\n"
                    "    raise RuntimeError('this module breaks inside a worker')\n"
                ),
            },
            expected_node_results=[
                ("model:event_view", "not_run", None, None, None, None),
                ("model:events", "not_run", None, None, None, None),
                ("model:gated", "not_run", None, None, None, None),
                ("model:orders", "not_run", None, None, None, None),
                ("source:raw_events", "not_run", None, None, None, None),
                ("source:raw_gate", "not_run", None, None, None, None),
                ("source:raw_gated", "not_run", None, None, None, None),
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_build_when_it_finishes_then_each_node_reports_what_it_did(
    test_case: NodeResultsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            nodes: list[tuple[str, str, int | None, int | None, int | None, str | None]] = list(
                control.execute(
                    "SELECT node_key, status, rows_affected, table_rows, rows_so_far, skipped_because_of "
                    "FROM sqb_run_nodes WHERE run_id=? AND kind='node' ORDER BY node_key",
                    (run["run_id"],),
                )
            )
        assert nodes == test_case.expected_node_results, f"{nodes}\n{worker.log.read_text()}"


@pytest.mark.parametrize(
    "test_case",
    [
        CheckResultsTestCase(
            "a singular audit reading a model the target doesn't have is not run, and the job succeeds",
            "SELECT 11 AS amount",
            "SELECT count(*) FROM orders",
            "success",
            [(1,)],
            files={
                "sql/models/payments.sql": (
                    "MODEL (description 'Payments.', materialized table);\nSELECT 11 AS amount\n"
                ),
                "sql/audits/singular/orders_have_payments.sql": (
                    'AUDIT (name "orders_have_payments", severity error);\n'
                    'SELECT o.amount FROM __ref("orders") o '
                    'LEFT JOIN __ref("payments") p ON o.amount = p.amount WHERE p.amount IS NULL\n'
                ),
            },
            expected_checks=[("audit:orders_have_payments", "not_run")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_build_when_an_audit_read_is_missing_then_the_audit_is_not_run(
    test_case: CheckResultsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        with sqlite3.connect(worker.control_store) as control:
            checks: list[tuple[str, str]] = list(
                control.execute(
                    "SELECT node_key, status FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='check' ORDER BY node_key",
                    (run["run_id"],),
                )
            )
        assert (run["status"], checks) == (
            test_case.expected_status,
            test_case.expected_checks,
        ), worker.log.read_text()


BATCHED_AUDITS: dict[str, dict[str, str]] = json.loads(
    Path("benchmarks/duckshop/edge_cases/orchestration/batched_audits.json").read_text()
)


@pytest.mark.parametrize(
    "test_case",
    [
        CheckResultsTestCase(
            description,
            "SELECT 1 AS amount",
            "SELECT amount FROM orders ORDER BY batch_id",
            "success",
            [(11,), (rows,)],
            files={
                "sql/models/order_events.sql": BATCHED_AUDITS[fixture]["order_events"],
                "sql/models/orders.sql": BATCHED_AUDITS[fixture]["orders"],
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\ndescription = "Build orders in batches."\n'
                    'select = "order_events orders"\n'
                    "\n[settings]\nignore_audit_failures = true\n"
                ),
            },
            expected_checks=[(key, status)],
        )
        for description, fixture, rows, key, status in [
            (
                "an audit that passes one batch and warns on the next finishes once, warned",
                "warns_in_one_batch",
                23,
                "audit:accepted_values:model:orders:amount",
                "warn",
            ),
            (
                "an audit that passes every batch and warns on the final table finishes once, warned",
                "warns_only_on_final",
                11,
                "audit:unique:model:orders:amount",
                "warn",
            ),
            (
                "an error audit that passes one batch and fails the next finishes once, failed",
                "fails_a_later_batch",
                23,
                "audit:accepted_values:model:orders:amount",
                "failed",
            ),
        ]
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_with_a_result_per_batch_when_a_worker_builds_then_its_check_finishes_once_with_the_worst(
    test_case: CheckResultsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        with sqlite3.connect(worker.control_store) as control:
            checks: list[tuple[str, str]] = list(
                control.execute(
                    "SELECT node_key, status FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='check' ORDER BY node_key",
                    (run["run_id"],),
                )
            )
            finished: list[tuple[str]] = control.execute(
                "SELECT payload FROM recall_events WHERE run_id=? "
                "AND event_type='run_check_finished' ORDER BY storage_id",
                (run["run_id"],),
            ).fetchall()
        changes: list[dict[str, Any]] = [json.loads(row[0])["change"]["change"] for row in finished]
        assert (
            run["status"],
            checks,
            [(change["node_key"], change["outcome"]) for change in changes],
        ) == (
            test_case.expected_status,
            test_case.expected_checks,
            test_case.expected_checks,
        ), worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


# How long a run may take to start waiting for a node another run holds.
HELD_NODE_SECONDS: float = 30.0
# How soon a run waiting for a node starts writing it once the holder releases it: a few grant polls.
HANDOFF_SECONDS: float = 10.0
# Ingress's loader chain behind an asset with no upstream: ingress alone writes `fetch_steps`.
HELD_SOURCE_FILES: dict[str, str] = INGRESS_LOADER_FILES | {
    "python/nodes/ready/asset.py": (
        "from sqlbuild.assets import asset\n\n\n"
        "@asset()\n"
        "def ready(ctx):\n"
        '    """Prepare the steps."""\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        HeldNodeRunTestCase(
            "a seed run loads its seed only once the run holding it releases it",
            WorkerExecutionTestCase(
                "a scheduled build beside a held seed",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files={
                    "sql/seeds/order_codes.csv": "code\nA\nZ\n",
                    "sql/seeds/order_codes.yml": Path(
                        "benchmarks/duckshop/edge_cases/orchestration/held_seed.yml"
                    ).read_text(),
                },
            ),
            ["seed", "--select", "order_codes"],
            "seed:order_codes",
            "SELECT code FROM order_codes ORDER BY code",
            [("A",), ("Z",)],
        ),
        HeldNodeRunTestCase(
            "Python ingress loads a source only once the run holding it releases it",
            WorkerExecutionTestCase(
                "a scheduled build beside a held managed source",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files=HELD_SOURCE_FILES,
            ),
            ["build", "--select", "+raw_steps", "--reload"],
            "source:fetch_steps",
            "SELECT step FROM raw_steps",
            [(1,)],
        ),
        HeldNodeRunTestCase(
            "a build creates a function its model calls only once the run holding it releases it",
            WorkerExecutionTestCase(
                "a scheduled build beside a held function",
                "SELECT 23 AS amount",
                "SELECT amount FROM orders",
                "success",
                [(23,)],
                files={
                    "sql/functions/sql/order_double.sql": Path(
                        "benchmarks/duckshop/edge_cases/orchestration/member_retry_functions/"
                        "order_double.sql"
                    ).read_text(),
                    "sql/models/held_function_orders.sql": Path(
                        "benchmarks/duckshop/edge_cases/orchestration/held_function_orders.sql"
                    ).read_text(),
                },
            ),
            ["build", "--select", "held_function_orders"],
            "udf:order_double",
            "SELECT amount FROM held_function_orders",
            [(46,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_another_run_holds_when_a_run_writing_it_starts_then_it_writes_only_once_released(
    test_case: HeldNodeRunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.execution,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        _ = worker_result(worker, test_case.execution)
        holder: ClaimedWorker = claimed_worker(
            worker.control_store.parent.parent,
            worker.api,
            {
                "target": "development",
                "snapshot_id": current_snapshot(worker.api, "development")["record"]["snapshot_id"],
            },
            node=test_case.held_node,
            job_key="orders_refresh_job",
        )
        report_worker_change(worker.api, holder, {"kind": "started"})
        run_id: str = request_adhoc(worker, test_case.adhoc)
        waiting: dict[str, Any] = wait_for_run(
            worker.api,
            worker.process,
            worker.log,
            run_id=run_id,
            pending=frozenset({"queued", "launched"}),
        )
        polled: bool = awaits_grant(worker.control_store, run_id, HELD_NODE_SECONDS)
        held: tuple[str, str] = run_and_node_status(
            worker.control_store, run_id, test_case.held_node
        )
        report_worker_change(
            worker.api, holder, {"kind": "claims_released", "node_keys": [test_case.held_node]}
        )
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        events: list[tuple[str, datetime]] = run_event_times(
            worker.control_store,
            run_id,
            frozenset({"run_node_waits", "run_node_waits_cleared", "resource_attempt_started"}),
        )
    order: list[str] = [event_type for event_type, _ in events]
    assert waiting["waiting_for"] == [
        {"node_key": test_case.held_node, "run_id": holder.run_id, "job_key": "orders_refresh_job"}
    ]
    assert polled, worker.log.read_text()
    assert held == ("running", "pending"), held
    assert run["status"] == "success", worker.log.read_text()
    assert order[:2] == ["run_node_waits", "run_node_waits_cleared"], order
    assert "resource_attempt_started" in order[2:], order
    assert order[2] == "resource_attempt_started", order
    assert (events[2][1] - events[1][1]).total_seconds() < HANDOFF_SECONDS, events
    assert (
        duckdb_rows(worker.project / "warehouse.duckdb", test_case.warehouse_query)
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        IntendedSkipGroupTestCase(
            f"{name}, a {mode} skip",
            backend,
            mode,
            expected_group="success",
            expected_members={
                "feed_job": "success",
                "orders_job": "success",
                "totals_job": "success",
            },
        )
        for name, backend, mode in (
            ("SQLite", "sqlite", "hard"),
            ("PostgreSQL", "postgres", "hard"),
            ("SQLite", "sqlite", "soft"),
            ("PostgreSQL", "postgres", "soft"),
            ("SQLite", "sqlite", "targets"),
            ("PostgreSQL", "postgres", "targets"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_member_node_that_skips_itself_on_purpose_when_other_members_read_what_it_held_back_then_they_end_as_one_build_would_and_the_group_succeeds(
    test_case: IntendedSkipGroupTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("all_job", "annual_orders_job_group"),
        files=intended_skip_group_files(test_case.mode),
        warehouse_setup=lambda path: (
            duckdb.connect(str(path))
            .execute("CREATE TABLE raw_gated AS SELECT 7 AS gated_id")
            .close()
        ),
    )
    with (
        control_database(test_case.backend) as url,
        scheduled_worker(tmp_path, monkeypatch, case, database_url=url) as worker,
    ):
        database: str = url or f"sqlite://{worker.control_store}"
        alone: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="all_job"
        )
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        members: dict[str, str] = dict(
            control_query(
                database,
                "SELECT job_key, status FROM sqb_runs WHERE parent_run_id=? ORDER BY job_key",
                group["run_id"],
            )
        )
        as_members: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT n.node_key, n.status, n.skipped_because_of FROM sqb_run_nodes n "
            "JOIN sqb_runs r ON r.run_id=n.run_id WHERE r.parent_run_id=? AND n.kind='node' "
            "ORDER BY n.node_key",
            group["run_id"],
        )
        as_one: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT node_key, status, skipped_because_of FROM sqb_run_nodes "
            "WHERE run_id=? AND kind='node' ORDER BY node_key",
            alone["run_id"],
        )
        assert (group["status"], members, as_members) == (
            test_case.expected_group,
            test_case.expected_members,
            as_one,
        ), (
            f"group: {group['status']} {members} {as_members}\n"
            f"one build: {alone['status']} {as_one}\n{worker.log.read_text()}"
        )


@pytest.mark.parametrize(
    "test_case",
    [
        SkipDecisionTestCase(
            f"{name}, {mode} skip, {'round-trip' if chain_reads else 'ingress'} chain, "
            f"view in {view_member}, {when}",
            backend,
            setup_sql,
            view_member,
            failing=failing,
            expected_group=group,
            expected_members=members,
            expected_ran=ran,
            chain_reads=chain_reads,
            skip_mode=mode,
        )
        for (name, backend), (
            mode,
            view_member,
            (when, setup_sql),
            failing,
            (group, members, ran),
            chain_reads,
        ) in product(
            (("SQLite", "sqlite"), ("PostgreSQL", "postgres")),
            (
                ("soft", "feeds_job", _TABLES_EXIST, (), _CHAIN_RUNS, ()),
                ("soft", "feeds_job", _FIRST_RUN, (), _ALL_SUCCEED, ()),
                ("soft", "rounds_job", _TABLES_EXIST, (), _CHAIN_RUNS, ()),
                ("soft", "rounds_job", _FIRST_RUN, (), _ALL_SUCCEED, ()),
                ("soft", "feeds_job", _VIEW_EXISTS, (), _CHAIN_RUNS, ()),
                ("soft", "feeds_job", _PRESENT_FAILS, ("present",), _FEED_FAILS, ()),
                (
                    "soft",
                    "feeds_job",
                    _ORDERS_AND_TABLES_EXIST,
                    (),
                    _CHAIN_RUNS,
                    _CHAIN_READS_ORDERS,
                ),
                ("soft", "feeds_job", _ORDERS_ONLY, (), _ALL_SUCCEED, _CHAIN_READS_ORDERS),
                ("hard", "feeds_job", _TABLES_EXIST, (), _HARD_SKIPS, ()),
                ("hard", "feeds_job", _FIRST_RUN, (), _HARD_SKIPS, ()),
                (
                    "hard",
                    "feeds_job",
                    _ORDERS_AND_TABLES_EXIST,
                    (),
                    _HARD_SKIPS,
                    _CHAIN_READS_ORDERS,
                ),
                ("hard", "feeds_job", _ORDERS_ONLY, (), _HARD_SKIPS, _CHAIN_READS_ORDERS),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_and_one_build_of_the_same_nodes_when_upstream_nodes_skip_or_fail_then_each_node_ends_as_one_build_decides(
    test_case: SkipDecisionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = skip_decision_files(
        view_member=test_case.view_member,
        failing=test_case.failing,
        chain_reads=test_case.chain_reads,
        present_flag=tmp_path / "absent_feed_present",
        skip_mode=test_case.skip_mode,
    )

    def setup(path: Path) -> None:
        with duckdb.connect(str(path)) as warehouse:
            for statement in test_case.setup_sql:
                warehouse.execute(statement)

    differences, status, members, ran, report = group_against_one_build(
        (tmp_path, monkeypatch), (test_case.backend, test_case.description), (files, setup)
    )
    assert (differences, status, members, ran) == (
        {},
        test_case.expected_group,
        test_case.expected_members,
        test_case.expected_ran,
    ), report


@pytest.mark.parametrize(
    "test_case",
    [
        BuiltBeforeTestCase("SQLite, the chain loads first", "sqlite", (), *_ALL_SUCCEED[:2]),
        BuiltBeforeTestCase(
            "SQLite, the chain loads round trip", "sqlite", _CHAIN_READS_ORDERS, *_ALL_SUCCEED[:2]
        ),
        BuiltBeforeTestCase("PostgreSQL, the chain loads first", "postgres", (), *_ALL_SUCCEED[:2]),
        BuiltBeforeTestCase(
            "PostgreSQL, the chain loads round trip",
            "postgres",
            _CHAIN_READS_ORDERS,
            *_ALL_SUCCEED[:2],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_of_every_node_before_when_a_group_runs_with_one_feed_absent_then_each_node_ends_as_one_build_decides(
    test_case: BuiltBeforeTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    present: Path = tmp_path / "absent_feed_present"
    files: dict[str, str] = skip_decision_files(
        view_member="feeds_job",
        failing=(),
        chain_reads=test_case.chain_reads,
        present_flag=present,
    )

    def setup(path: Path) -> None:
        with duckdb.connect(str(path)) as warehouse:
            warehouse.execute(_ORDERS)
        present.touch()
        built: subprocess.CompletedProcess[str] = subprocess.run(
            [
                str(Path(sys.executable).with_name("sqb")),
                "build",
                "--target",
                "development",
                "--select",
                SKIP_DECISION_SELECTION,
            ],
            cwd=path.parent,
            capture_output=True,
            text=True,
            check=False,
        )
        present.unlink()
        assert built.returncode == 0, built.stdout + built.stderr

    differences, status, members, _, report = group_against_one_build(
        (tmp_path, monkeypatch), (test_case.backend, test_case.description), (files, setup)
    )
    assert (differences, status, members) == (
        {},
        test_case.expected_group,
        test_case.expected_members,
    ), report


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description=description,
            model_sql=Path(
                "benchmarks/duckshop/edge_cases/order_through_unselected/sql/models/orders.sql"
            )
            .read_text()
            .split(");", 1)[1]
            .strip(),
            warehouse_query="SELECT (SELECT amount FROM orders) = (SELECT amount FROM order_totals)",
            expected_status="success",
            expected_rows=[(True,)],
            files=ORDER_THROUGH_VIEW_FILES | jobs,
            default_job_files={},
            queued=(queued,),
            warehouse_setup=lambda path: (
                duckdb.connect(str(path))
                .execute(
                    "CREATE TABLE orders AS SELECT 1 AS amount; "
                    "CREATE VIEW order_view AS SELECT amount FROM orders"
                )
                .close()
            ),
        )
        for description, queued, jobs in (
            (
                "a job run",
                "annual_orders_job",
                {
                    "orchestration/jobs/annual_orders_job.toml": (
                        'name = "annual_orders_job"\ndescription = "Build orders and totals."\n'
                        'select = "orders order_totals"\n'
                    ),
                },
            ),
            (
                "a group member building both",
                "annual_orders_job_group",
                {
                    "orchestration/jobs/annual_orders_job.toml": (
                        'name = "annual_orders_job"\ndescription = "Build orders and totals."\n'
                        'select = "orders order_totals"\n'
                    ),
                    "orchestration/job_groups/annual_orders_job_group.toml": (
                        'name = "annual_orders_job_group"\ndescription = "Build orders."\n'
                        'jobs = ["annual_orders_job"]\n'
                    ),
                },
            ),
            (
                "two group members split by the view",
                "annual_orders_job_group",
                {
                    "orchestration/jobs/orders_job.toml": (
                        'name = "orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
                    ),
                    "orchestration/jobs/totals_job.toml": (
                        'name = "totals_job"\ndescription = "Build totals."\n'
                        'select = "order_totals"\n'
                    ),
                    "orchestration/job_groups/annual_orders_job_group.toml": (
                        'name = "annual_orders_job_group"\ndescription = "Build orders."\n'
                        'jobs = ["totals_job", "orders_job"]\n'
                    ),
                },
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_selected_model_read_through_an_unselected_view_when_a_worker_builds_then_its_reader_starts_after_it(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key=test_case.queued[0]
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            # Each node's first start and last end across the members that build it; the
            # group's own summary rows never start.
            times: dict[str, tuple[str, str]] = {
                key: (started, ended)
                for key, started, ended in control.execute(
                    "SELECT n.node_key, min(n.started_at), max(n.ended_at) FROM sqb_run_nodes n "
                    "JOIN sqb_runs r ON r.run_id=n.run_id WHERE r.root_run_id=? AND n.kind='node' "
                    "AND n.started_at IS NOT NULL GROUP BY n.node_key",
                    (run["run_id"],),
                )
            }
    assert {"model:orders", "model:order_totals"} <= set(times), times
    assert times["model:orders"][1] <= times["model:order_totals"][0], times
    assert (
        duckdb_rows(worker.project / "warehouse.duckdb", test_case.warehouse_query)
        == test_case.expected_rows
    )
