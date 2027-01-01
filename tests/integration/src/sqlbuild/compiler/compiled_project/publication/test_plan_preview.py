"""A location plans from the server's synced copy and never opens the warehouse to do it."""

import json
import os
import sqlite3
import subprocess
import sys
import time
from contextlib import closing
from datetime import UTC, datetime
from itertools import chain
from pathlib import Path
from textwrap import dedent
from typing import Any

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ChangedBuildEveryReasonTestCase,
    ChangedBuildPublicationTestCase,
    ChangedBuildReplanTestCase,
    ChangedPlanPreviewTestCase,
    FailedPlanTestCase,
    HeldPlanTestCase,
    LocationCantRunTestCase,
    PlanCopyCleanupTestCase,
    PlanPreviewTestCase,
    PlanWakeTestCase,
    PythonFanOutPlanTestCase,
    RecordedMovePreviewTestCase,
    SinkPlanPreviewTestCase,
    SyncedFreshnessTestCase,
    UnknownSourceAccessTestCase,
    UnsyncedHistoryPlanTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.catalog.helpers import (
    request_plan,
    request_warehouse_sync,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    INCREMENTAL_MOVE_HEADER,
    ORDER_SKEW_SECONDS,
    REGION_PROVIDER_FILES,
    changed_build_and_plan_from_copy,
    changed_build_report,
    changed_runs,
    every_reason_files,
    fan_out_files,
    fan_out_rates,
    hold_write_lock,
    live_plan,
    location_process,
    moved_model_plans,
    plan_before_sync,
    plan_each,
    plan_from_copy,
    plans_from_copy,
    run_sqb,
    served_copy,
    snapshot_api,
    wait_for_generation,
    wait_for_idle_sync,
    wait_for_location_work,
    wait_for_log_count,
    wait_for_warehouse_sync_health,
    will_run_count,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings.helpers import (
    job_settings_location,
    preview,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_EXPRESSION: str = "SELECT * FROM (VALUES (1, 100)) AS refunds(refund_id, amount_cents)"
_SOURCES: str = dedent(
    """
    sources:
      - name: raw_refunds
        description: Refunds described from an inline query.
        expression: |
          {expression}
        type_enforcement: true
        freshness:
          column: refund_id
        columns:
          - name: refund_id
            type: INTEGER
          - name: amount_cents
            type: INTEGER
    """
).strip()
_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n[connections.local]\ndatabase = "warehouse.db"\n'
        '[targets.development]\nschema = "main"\n'
    ),
    "sql/seeds/raw_orders.csv": "id,ordered_at\n1,2026-01-01 00:00:00\n2,2026-01-01 01:00:00\n",
    "sql/seeds/raw_orders.yml": dedent(
        """
        seeds:
          - name: raw_orders
            description: Raw orders.
            columns:
              - name: id
                type: INTEGER
              - name: ordered_at
                type: TIMESTAMP
        """
    ).strip()
    + "\n",
    "sql/models/orders.sql": dedent(
        """
        MODEL (description "Orders by timestamp cursor.",
          materialized incremental,
          incremental_strategy append,
          cursor ordered_at,
          cursor_type timestamp,
          cursor_grain second,
        );

        SELECT id, ordered_at FROM __seed("raw_orders")
        """
    ).strip()
    + "\n",
    "sql/models/daily_orders.sql": dedent(
        """
        MODEL (description "Daily orders rebuilt over a lookback.",
          materialized incremental,
          incremental_strategy delete_insert,
          cursor ordered_at,
          cursor_type timestamp,
          cursor_grain second,
          lookback 1d,
        );

        SELECT id, ordered_at FROM __seed("raw_orders")
        WHERE ordered_at >= __cursor_start() AND ordered_at < __cursor_end()
        """
    ).strip()
    + "\n",
    "sql/models/order_count.sql": dedent(
        """
        MODEL (description "Order count without a cursor.", materialized table);

        SELECT COUNT(*) AS order_count FROM __seed("raw_orders")
        """
    ).strip()
    + "\n",
    "sql/models/refunds.sql": dedent(
        """
        MODEL (description "Refunds.", materialized table);

        SELECT refund_id, amount_cents FROM __source("raw_refunds")
        """
    ).strip()
    + "\n",
    "sql/sources/raw.yml": _SOURCES.format(expression=_EXPRESSION) + "\n",
}
_SELECTION: list[str] = [
    "model:daily_orders",
    "model:order_count",
    "model:orders",
    "model:refunds",
]
_UNKNOWN: list[str] = [
    "source freshness",
    "retention",
    "column rename support",
    "sources outside mirrored schemas",
    "recorded migrations",
]
_HELD: str = "Planning from the published compiled project."
_SCOPE_EDGE_PROJECTIONS: str = "scope_edge_projections"
_HELD_TESTS: str = "Planned the publication's 1 SQL tests once for previews."
_REFUNDS_TEST: str = (
    "TEST ();\n\nWITH\n"
    "__source__raw_refunds AS (SELECT 1 AS refund_id, 100 AS amount_cents),\n"
    "__expected__refunds AS (SELECT 1 AS refund_id, 100 AS amount_cents)\n"
)
_SYNCED_READING: str = "Reading the synced warehouse state..."
_REPLAYED: str = (
    "cursor window of daily_orders (the run starts it away from the last build's cursor)"
)

_SYNCED: str = "Warehouse history synchronization completed"
_PLANNED: str = "Planned what changed"
# The location's limits on the printed plan and on the document the server stores.
_OUTPUT_LIMIT: int = 64 * 1024 * 1024
_DOCUMENT_LIMIT: int = 8 * 1024 * 1024


_FUNCTION_CALLER_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n[connections.local]\ndatabase = "warehouse.db"\n'
        '[targets.development]\nschema = "main"\n'
    ),
    "sql/seeds/orders.csv": "id,ordered_at,amount\n1,2026-09-01,10\n2,2026-09-02,20\n",
    "sql/seeds/orders.yml": (
        "seeds:\n- name: orders\n  description: Orders.\n  columns:\n"
        "  - name: id\n    type: INTEGER\n  - name: ordered_at\n    type: DATE\n"
        "  - name: amount\n    type: INTEGER\n"
    ),
    "sql/functions/sql/udf__adjust_amount.sql": (
        "FUNCTION (description 'Adjusted amount.',\n  arguments (amount INTEGER),\n"
        "  returns INTEGER,\n);\n\namount + 1\n"
    ),
    "sql/models/order_amounts.sql": (
        "MODEL (description 'Adjusted order amounts.',\n  materialized incremental,\n"
        "  incremental_strategy merge,\n  unique_key [id],\n  cursor ordered_at,\n"
        "  cursor_type timestamp,\n  cursor_grain day,\n"
        "  cursor_inputs (\n    orders ordered_at,\n  ),\n"
        "  replay_on_change full,\n  full_refresh false,\n);\n\n"
        "SELECT id, CAST(ordered_at AS DATE) AS ordered_at,\n"
        '  __udf("udf__adjust_amount")(amount) AS adjusted_amount\nFROM __seed("orders")\n'
    ),
}


_CANT_RUN: list[dict[str, object]] = [
    {
        "reason": "missing_secret",
        "provider": "region",
        "path": "python/providers/region.py",
        "variables": ["WORKER_ENV_REGION_CODE", "WORKER_ENV_TOKEN"],
        "nodes": ["source:raw_regions"],
        "readers": ["model:orders"],
        "sinks": [],
        "env_file": ".env",
    }
]


_SINK_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n[connections.local]\ndatabase = "warehouse.db"\n'
        '[connections.delivered]\nkind = "filesystem"\nroot = "${ENV:SQB_TEST_SINK_ROOT}"\n'
        '[targets.development]\nschema = "main"\n'
        '[targets.development.sinks.serving]\nconnection = "delivered"\n'
        '[targets.development.sinks.archive]\nconnection = "delivered"\n'
        'path = "archive"\n'
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table,\n"
        "  sinks ((to serving, table orders, write_strategy replace),\n"
        "    (to archive, table orders_archive, write_strategy replace)));\n"
        "SELECT 23 AS amount\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        PlanPreviewTestCase(
            description="matching observations plan like the live warehouse",
            edited_files={},
            injected_sql=(),
            expected_window_models=("orders",),
            expected_unplanned_cursor_models=(),
            expected_added_unknowns=(_REPLAYED,),
        ),
        PlanPreviewTestCase(
            description="a cursor_max from no successful build is not a cursor position",
            edited_files={},
            injected_sql=(
                "INSERT INTO main._sqlbuild_observations VALUES ('injected-orders', 'cursor_max', "
                "'orders', 'timestamp', '2099-01-01 00:00:00', 'injected-run', "
                "'2099-01-01 00:00:00')",
            ),
            expected_window_models=(),
            expected_unplanned_cursor_models=("orders",),
            expected_added_unknowns=(
                "cursor position of orders (no successful build recorded it)",
                _REPLAYED,
            ),
        ),
        PlanPreviewTestCase(
            description="an edited expression plans its declared columns and says so",
            edited_files={
                "sql/sources/raw.yml": _SOURCES.format(expression=f"{_EXPRESSION} WHERE true")
                + "\n"
            },
            injected_sql=(),
            expected_window_models=("orders",),
            expected_unplanned_cursor_models=(),
            expected_added_unknowns=(
                _REPLAYED,
                "query columns of expression source raw_refunds (planned as declared)",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_synced_location_when_a_plan_is_requested_then_it_plans_from_the_copy_without_the_warehouse(
    test_case: PlanPreviewTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    with duckdb.connect(project / "warehouse.db") as warehouse:
        for statement in test_case.injected_sql:
            _ = warehouse.execute(statement)
    write_files(project_dir=project, files=test_case.edited_files)
    live_run: subprocess.CompletedProcess[str] = live_plan(project, _SELECTION)
    assert live_run.returncode == 0, live_run.stderr
    live: dict[str, Any] = json.loads(live_run.stdout)
    log: Path = tmp_path / "location.log"
    refused, preview = plan_from_copy(tmp_path, project, _SELECTION, {})

    assert refused.returncode != 0
    assert "synced_copy" in preview, log.read_text()
    synced: dict[str, Any] = preview.pop("synced_copy")
    assert synced["synced_at"] is not None
    timings: dict[str, Any] = preview.pop("timings")
    assert "timings" not in live
    assert timings["planned_from"] == "synced_state"
    assert timings["work"][_SCOPE_EDGE_PROJECTIONS] == 2, (
        "a plan builds its scope's upstream and downstream edges once each, however many steps read them"
    )
    step_names: list[str] = [step["name"] for step in timings["steps"]]
    assert step_names[-1] == "Other"
    assert "Other" not in step_names[:-1]
    assert sum(step["seconds"] for step in timings["steps"]) == pytest.approx(
        timings["total_seconds"], abs=0.01
    )
    assert synced["unknown_until_run"] == [*_UNKNOWN, *test_case.expected_added_unknowns]
    live_models: dict[str, dict[str, Any]] = {model["name"]: model for model in live.pop("models")}
    preview_models: dict[str, dict[str, Any]] = {
        model["name"]: model for model in preview.pop("models")
    }
    live_replayed: dict[str, Any] = live_models.pop("daily_orders")
    preview_replayed: dict[str, Any] = preview_models.pop("daily_orders")
    assert live_replayed["cursor"]["resolved_bounds"]["start"] is not None
    assert (preview_replayed["action"], preview_replayed["reason"]) == (
        live_replayed["action"],
        live_replayed["reason"],
    )
    live_freshness: dict[str, Any] = live["metadata"].pop("direct_source_freshness")
    preview_freshness: dict[str, Any] = preview["metadata"].pop("direct_source_freshness")
    assert live_freshness["observed_source_names"] == ["raw_refunds"]
    assert preview_freshness["unknown_source_details"] == [
        {
            "message": "a plan preview does not observe source freshness",
            "reason": "error",
            "source_name": "raw_refunds",
        }
    ]
    assert synced["cursor_window_starts"] == {
        name: live_models[name]["cursor_bounds"]["start"]
        for name in test_case.expected_window_models
    }
    for name in (*test_case.expected_window_models, *test_case.expected_unplanned_cursor_models):
        for model in (live_models[name], preview_models.pop(name)):
            assert model["action"] == "incremental_append"
            assert model["reason"] == "normal_incremental"
        _ = live_models.pop(name)
    assert preview_models == live_models
    assert preview == live


@pytest.mark.parametrize(
    "test_case",
    [
        SinkPlanPreviewTestCase(
            description="a model frozen with one of its sinks plans only that delivery, from the model",
            selection=["model:orders", "sink:orders.serving"],
            expected_sinks=[("orders.serving", "deliver")],
        ),
        SinkPlanPreviewTestCase(
            description="a model frozen with both its sinks plans both deliveries",
            selection=["model:orders", "sink:orders.archive", "sink:orders.serving"],
            expected_sinks=[("orders.serving", "deliver"), ("orders.archive", "deliver")],
        ),
        SinkPlanPreviewTestCase(
            description="a model frozen without its sinks plans none, as its worker builds none",
            selection=["model:orders"],
            expected_sinks=[],
        ),
        SinkPlanPreviewTestCase(
            description="a sink without its model plans its delivery from the existing table",
            selection=["sink:orders.serving"],
            expected_sinks=[("orders.serving", "existing_table")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_selection_with_a_model_sink_when_a_location_plans_it_then_the_plan_holds_the_sink(
    test_case: SinkPlanPreviewTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQB_TEST_SINK_ROOT", str(tmp_path / "delivered"))
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_SINK_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stdout + built.stderr

    _, preview = plan_from_copy(tmp_path, project, test_case.selection, {})

    assert [(sink["name"], sink["action"]) for sink in preview.get("sinks", [])] == (
        test_case.expected_sinks
    ), preview


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedPlanPreviewTestCase(
            description="an edited model is the only change the copy names",
            edited_model="sql/models/order_count.sql",
            edit=("AS order_count", "AS order_count, 1 AS batch"),
            expected_changed={
                "counts": ["definition"],
                "reach": "job",
                "runs": [
                    {
                        "node": "model:order_count",
                        "reason": "planner change (query_changed)",
                        "downstream_of": None,
                    }
                ],
                "held_back": [],
                "unchanged": ["model:daily_orders", "model:orders", "model:refunds"],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_edited_model_when_a_changed_plan_is_requested_then_the_copy_names_what_changed(
    test_case: ChangedPlanPreviewTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    edited: str = _PROJECT_FILES[test_case.edited_model].replace(*test_case.edit)
    write_files(project_dir=project, files={test_case.edited_model: edited})
    live_run: subprocess.CompletedProcess[str] = live_plan(project, _SELECTION, "--changed")
    assert live_run.returncode == 0, live_run.stderr

    refused, preview = plan_from_copy(tmp_path, project, _SELECTION, {"changed": True})

    assert refused.returncode != 0
    assert preview.get("changed") == test_case.expected_changed, (
        tmp_path / "location.log"
    ).read_text()
    assert preview["changed"] == json.loads(live_run.stdout)["changed"]


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildPublicationTestCase(
            description="an edited model publishes as changed and its reader as downstream",
            edit=("AS order_count", "AS order_count, 1 AS batch"),
            expected_published={
                "never_built": [],
                "loads": [],
                "python_assets": [],
                "changed": ["model:order_count"],
                "downstream": ["model:order_summary"],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_edited_model_when_the_location_plans_what_changed_then_it_publishes_what_the_changed_plan_runs(
    test_case: ChangedBuildPublicationTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    summary: str = (
        'MODEL (description "Order count summary.", materialized table);\n\n'
        'SELECT order_count FROM __ref("order_count")\n'
    )
    write_files(
        project_dir=project, files=_PROJECT_FILES | {"sql/models/order_summary.sql": summary}
    )
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    edited: str = _PROJECT_FILES["sql/models/order_count.sql"].replace(*test_case.edit)
    write_files(project_dir=project, files={"sql/models/order_count.sql": edited})
    # The selection the server freezes `sqb build --changed` to: every node a build runs.
    selection: list[str] = sorted([*_SELECTION, "model:order_summary", "seed:raw_orders"])

    published, plan = changed_build_and_plan_from_copy(tmp_path, project, selection)

    assert published == changed_build_report(plan), (tmp_path / "location.log").read_text()
    assert published == test_case.expected_published


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildEveryReasonTestCase(
            description="never built, load, Python, changed and downstream nodes each list once",
            excluded="order_regions",
            edited_model="sql/models/stg_orders.sql",
            edit=("SELECT order_id, region FROM", "SELECT order_id, region, 1 AS batch FROM"),
            expected_published={
                "never_built": ["model:order_regions"],
                "loads": ["source:raw_rates"],
                "python_assets": ["asset:score_orders"],
                "changed": ["model:stg_orders"],
                "downstream": ["model:order_totals"],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_nodes_that_run_for_every_reason_when_the_location_plans_what_changed_then_it_publishes_each_once_as_will_run_counts(
    test_case: ChangedBuildEveryReasonTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    files: dict[str, str] = every_reason_files(_PROJECT_FILES["sqlbuild_project.toml"])
    write_files(project_dir=project, files=files)
    built: subprocess.CompletedProcess[str] = run_sqb(
        project, "build", "--target", "development", "--exclude", test_case.excluded
    )
    assert built.returncode == 0, built.stderr
    edited: str = files[test_case.edited_model].replace(*test_case.edit)
    write_files(project_dir=project, files={test_case.edited_model: edited})

    published, plan = changed_build_and_plan_from_copy(tmp_path, project, [])

    lists: dict[str, list[str]] = {key: sorted(nodes) for key, nodes in published.items()}
    listed: list[str] = list(chain.from_iterable(lists.values()))
    assert lists == test_case.expected_published, (tmp_path / "location.log").read_text()
    assert lists == changed_build_report(plan), plan
    assert len(set(listed)) == len(listed) == will_run_count(plan), plan


@pytest.mark.parametrize(
    "test_case",
    [
        PythonFanOutPlanTestCase(
            description="printed diffs past the 64 MiB output limit",
            assets=80,
            rows=20_000,
            expected_printed_bytes=(_OUTPUT_LIMIT, 2 * _OUTPUT_LIMIT),
            expected_changed_modules=["imported module python/nodes/shared/rates.py"],
            expected_identity_diff_stats={
                "dependency": {"added": 1, "removed": 1, "whitespace_only": False}
            },
        ),
        PythonFanOutPlanTestCase(
            description="printed diffs within the output limit past the 8 MiB document limit",
            assets=12,
            rows=20_000,
            expected_printed_bytes=(_DOCUMENT_LIMIT, _OUTPUT_LIMIT),
            expected_changed_modules=["imported module python/nodes/shared/rates.py"],
            expected_identity_diff_stats={
                "dependency": {"added": 1, "removed": 1, "whitespace_only": False}
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_python_nodes_sharing_an_edited_helper_when_the_location_plans_what_changed_then_it_counts_their_diffs(
    test_case: PythonFanOutPlanTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=fan_out_files(
            _PROJECT_FILES["sqlbuild_project.toml"], test_case.assets, test_case.rows
        ),
    )
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    write_files(project_dir=project, files=fan_out_rates(test_case.rows, 7))
    printed: subprocess.CompletedProcess[str] = run_sqb(
        project, "plan", "--json", "--target", "development"
    )
    assert printed.returncode == 0, printed.stderr
    low, high = test_case.expected_printed_bytes
    assert low < len(printed.stdout.encode()) < high, len(printed.stdout.encode())
    cli_nodes: list[dict[str, Any]] = json.loads(printed.stdout)["python_nodes"]

    published, plan = changed_build_and_plan_from_copy(tmp_path, project, [])

    names: list[str] = sorted(
        [
            "asset:score_orders",
            *(f"asset:score_orders_{copy:03d}" for copy in range(test_case.assets)),
        ]
    )
    assert published["python_assets"] == names, (tmp_path / "location.log").read_text()
    assert [(node["name"], node["identity_status"]) for node in plan["python_nodes"]] == [
        (node["name"], node["identity_status"]) for node in cli_nodes
    ]
    for node in plan["python_nodes"]:
        assert node["changed_modules"] == test_case.expected_changed_modules, node["name"]
        assert node["identity_diff_stats"] == test_case.expected_identity_diff_stats, node["name"]
        assert "identity_diff" not in node, node["name"]
    for node in cli_nodes:
        assert node["changed_modules"] == test_case.expected_changed_modules, node["name"]
        assert "dependency_diff" in node["identity_diff"], node["name"]


@pytest.mark.parametrize(
    "test_case",
    [
        ChangedBuildReplanTestCase(
            description="a publication and a sync that mirrors a new build each plan again",
            edit=("AS order_count", "AS order_count, 1 AS batch"),
            expected_published={
                "never_built": [],
                "loads": [],
                "python_assets": [],
                "changed": ["model:order_count"],
                "downstream": [],
            },
            expected_rebuilt={
                "never_built": [],
                "loads": [],
                "python_assets": [],
                "changed": [],
                "downstream": [],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_served_location_when_syncs_complete_then_it_replans_only_after_publication_or_an_applied_change(
    test_case: ChangedBuildReplanTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    built_at: float = time.monotonic()
    edited: str = _PROJECT_FILES["sql/models/order_count.sql"].replace(*test_case.edit)
    write_files(project_dir=project, files={"sql/models/order_count.sql": edited})
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"

    def changed_build() -> dict[str, list[str]]:
        with closing(sqlite3.connect(control)) as database:
            row: tuple[str] | None = database.execute(
                "SELECT report_json FROM sqb_changed_builds"
            ).fetchone()
        assert row is not None, "the location reported its changed build"
        return json.loads(row[0])

    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location-worker",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        first: str = wait_for_log_count(location, log, _PLANNED, 1)
        assert first.index(_SYNCED) < first.index(_PLANNED), (
            "a publication plans what changed once its sync completes, not from the old copy"
        )
        assert changed_build() == test_case.expected_published, log.read_text()

        _ = wait_for_location_work(api, request_warehouse_sync(control), location, log)
        _ = wait_for_log_count(location, log, _SYNCED, 2)
        # A later plan request runs on a later turn, after any plan the completed sync started.
        _ = wait_for_location_work(api, request_plan(control, ["model:orders"]), location, log)
        assert log.read_text().count(_PLANNED) == 1, "a sync that applied nothing keeps the count"

        time.sleep(max(0.0, built_at + ORDER_SKEW_SECONDS - time.monotonic()))
        rebuilt: subprocess.CompletedProcess[str] = run_sqb(
            project, "build", "--target", "development"
        )
        assert rebuilt.returncode == 0, rebuilt.stderr
        _ = wait_for_location_work(api, request_warehouse_sync(control), location, log)
        _ = wait_for_log_count(location, log, _PLANNED, 2)
        # The log shows which sync the second plan followed and what each sync read.
        assert changed_build() == test_case.expected_rebuilt, (
            f"a sync that mirrored the new build plans again\n{log.read_text()}"
        )


@pytest.mark.parametrize(
    "test_case",
    [
        HeldPlanTestCase(
            description=(
                "only the plan that sets variables compiles the project again; the other two "
                "and the changed-build count plan from the published project, and the same "
                "request again returns the kept plan unless it asks to plan again"
            ),
            settings=(
                {"changed": True},
                {"changed": True, "vars": {"batch": "2"}},
                {"changed": True},
                {"changed": True},
            ),
            fresh=frozenset({2}),
            expected_runs=((), ("model:order_count",), (), ()),
            expected_compiles=1,
            expected_held_plans=3,
            expected_held_test_plannings=2,
            expected_reused=(False, False, False, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_plan_requests_when_the_location_plans_them_then_only_variables_compile_the_project_again(
    test_case: HeldPlanTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    files: dict[str, str] = _PROJECT_FILES | {
        # One slot: the changed-build count plans in the runtime that compiles, previews in the slot's.
        "sqlbuild_project.toml": _PROJECT_FILES["sqlbuild_project.toml"]
        + '[vars]\nbatch = "1"\n\n[control]\nplan_slots = 1\n',
        "sql/models/order_count.sql": _PROJECT_FILES["sql/models/order_count.sql"].replace(
            "AS order_count", "AS order_count, @@batch AS batch"
        ),
        "tests/unit/test_refunds.sql": _REFUNDS_TEST,
    }
    write_files(project_dir=project, files=files)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    requests: list[tuple[list[str], dict[str, object]]] = [
        (["model:order_count"], settings) for settings in test_case.settings
    ]

    plans: list[dict[str, Any]] = plans_from_copy(tmp_path, project, requests, test_case.fresh)

    log: str = (tmp_path / "location.log").read_text()
    assert tuple(map(changed_runs, plans)) == test_case.expected_runs, log
    assert tuple("reused_from" in plan["timings"] for plan in plans) == test_case.expected_reused
    assert log.count("Project compile  START") == test_case.expected_compiles, log
    assert log.count(_HELD) == test_case.expected_held_plans, log
    # Each runtime's published project plans every SQL test once, the compiling runtime's for the
    # changed-build count and the slot's for its previews; the plan with variables plans its own.
    assert log.count(_HELD_TESTS) == test_case.expected_held_test_plannings, log
    assert log.count(_SYNCED_READING) == test_case.expected_held_plans + 1, log
    assert "Warehouse connected" not in log, "a synced copy opens no warehouse connection"


@pytest.mark.parametrize(
    "test_case",
    [
        UnsyncedHistoryPlanTestCase(
            description="the changed plan alone",
            settings=({"changed": True},),
            expected_changed_runs=(),
        ),
        UnsyncedHistoryPlanTestCase(
            description="after a plan that reads no history",
            settings=({}, {"changed": True}),
            expected_changed_runs=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plan_without_history_when_a_changed_plan_follows_in_its_runtime_then_it_reads_the_history(
    test_case: UnsyncedHistoryPlanTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    files: dict[str, str] = _PROJECT_FILES | {
        # One slot: both previews plan in the slot's runtime, the changed-build count in another.
        "sqlbuild_project.toml": _PROJECT_FILES["sqlbuild_project.toml"]
        + "\n[control]\nplan_slots = 1\n",
    }
    write_files(project_dir=project, files=files)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    requests: list[tuple[list[str], dict[str, object]]] = [
        (["model:order_count"], settings) for settings in test_case.settings
    ]

    with served_copy(tmp_path, project) as served:
        wait_for_idle_sync(served.location, served.log)
        # Holding the warehouse keeps the new publication's sync from completing, so no
        # changed-build count reads the history first: the plans are the first to read the copy.
        with hold_write_lock(project / "warehouse.db"):
            write_files(
                project_dir=project,
                files={
                    "sql/models/order_dates.sql": (
                        'MODEL (description "Order dates.", materialized view);\n'
                        'SELECT ordered_at FROM __ref("orders")\n'
                    )
                },
            )
            _ = wait_for_generation(served.api, "development", 2, served.location, served.log)
            plans: list[dict[str, Any]] = plan_each(
                served, requests, frozenset(range(len(requests)))
            )

    log: str = (tmp_path / "location.log").read_text()
    assert changed_runs(plans[-1]) == test_case.expected_changed_runs, (
        f"nothing changed since the build, so the changed plan runs nothing\n{log}"
    )


@pytest.mark.parametrize(
    "test_case",
    [
        UnknownSourceAccessTestCase(
            description="a source the synced state does not list is unknown, not probed",
            added_files={
                "sql/sources/customers.yml": dedent(
                    """
                    sources:
                      - name: raw_customers
                        description: Customers loaded outside this project.
                        schema: main
                        table: raw_customers
                        columns:
                          - name: customer_id
                            type: INTEGER
                    """
                ).strip()
                + "\n",
                "sql/models/customers.sql": (
                    'MODEL (description "Customers.", materialized table);\n'
                    'SELECT customer_id FROM __source("raw_customers")\n'
                ),
            },
            selection=["model:customers"],
            expected_unknown="read access to these sources",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unlisted_source_when_the_location_previews_a_plan_then_its_read_access_is_unknown(
    test_case: UnknownSourceAccessTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    write_files(project_dir=project, files=test_case.added_files)

    _, preview = plan_from_copy(tmp_path, project, test_case.selection, {})

    assert "error" not in preview, preview
    assert test_case.expected_unknown in preview["synced_copy"]["unknown_until_run"], preview


@pytest.mark.parametrize(
    "test_case",
    [
        SyncedFreshnessTestCase(
            description="a warehouse source's metadata freshness is unknown, not a failed lookup",
            files={
                "sqlbuild_project.toml": (
                    'name = "orders"\nadapter = "snowflake"\ndefault_target = "dev"\n'
                    '[connections.warehouse]\naccount = "example-account"\nuser = "example_user"\n'
                    '[targets.dev]\nconnection = "warehouse"\ndatabase = "ANALYTICS"\n'
                    'schema = "DEV"\n'
                ),
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Raw orders.
                        database: RAW
                        schema: SHOP
                        table: ORDERS
                        columns:
                          - name: order_id
                            type: VARCHAR
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": (
                    "MODEL (description 'Orders.', materialized table);\n"
                    'SELECT order_id FROM __source("raw_orders")\n'
                ),
            },
            expected_absent="Freshness metadata  FAIL",
            expected_line="Freshness metadata  OK (1 source, 1 unknown)",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_synced_copy_when_a_preview_reads_source_freshness_then_it_is_unknown_without_a_failure(
    test_case: SyncedFreshnessTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=test_case.files)

    outcome, log = plan_before_sync(tmp_path, project, {"changed": True})

    assert outcome["kind"] == "plan", log
    assert "error" not in outcome["document"], outcome
    assert test_case.expected_absent not in log, log
    assert test_case.expected_line in log, log


@pytest.mark.parametrize(
    "test_case",
    [
        FailedPlanTestCase(
            description="a full_refresh false caller of a changed function cannot rebuild",
            files=_FUNCTION_CALLER_FILES,
            edited_file="sql/functions/sql/udf__adjust_amount.sql",
            edit=("amount + 1", "amount + 100"),
            selection=["model:order_amounts"],
            expected_error_model="order_amounts",
            expected_code="S203",
            expected_reason="model 'order_amounts' sets full_refresh false",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_that_cannot_be_planned_when_the_location_plans_it_then_its_error_row_is_stored(
    test_case: FailedPlanTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=test_case.files)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    edited: Path = project / test_case.edited_file
    _ = edited.write_text(
        edited.read_text(encoding="utf-8").replace(*test_case.edit), encoding="utf-8"
    )

    published, plan = changed_build_and_plan_from_copy(tmp_path, project, test_case.selection)

    rows: dict[str, dict[str, Any]] = {model["name"]: model for model in plan["models"]}
    error: dict[str, Any] = rows[test_case.expected_error_model]["error"]
    assert plan["has_errors"] is True, plan
    assert rows[test_case.expected_error_model]["action"] == "error", plan
    assert error["code"] == test_case.expected_code, plan
    assert test_case.expected_reason in error["message"], plan
    assert published["changed"] == [] and published["downstream"] == [], published
    assert published["failing"] == (
        f"Can't plan 1 model: {test_case.expected_error_model}: {error['message']}"
    ), published


@pytest.mark.parametrize(
    "test_case",
    [
        LocationCantRunTestCase(
            description="the held project plans what can't run",
            settings={},
            expected_cant_run=_CANT_RUN,
        ),
        LocationCantRunTestCase(
            description="variables compile the project again and still plan what can't run",
            settings={"vars": {"batch": "2"}},
            expected_cant_run=_CANT_RUN,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_provider_missing_secrets_when_the_location_plans_then_the_plan_says_what_cant_run(
    test_case: LocationCantRunTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.db"\n'
                '[targets.dev]\nschema = "main"\n[vars]\nbatch = "1"\n'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\n"
                'SELECT CAST(code AS BIGINT) AS amount FROM __source("raw_regions")\n'
            ),
        }
        | REGION_PROVIDER_FILES,
    )

    outcome, log = plan_before_sync(
        tmp_path, project, test_case.settings, ("source:raw_regions", "model:orders")
    )

    assert outcome["kind"] == "plan", log
    assert outcome["document"].get("cant_run") == test_case.expected_cant_run, (outcome, log)


@pytest.mark.parametrize(
    "test_case",
    [
        RecordedMovePreviewTestCase(
            description="a table whose move is recorded plans it done without its origin",
            header="materialized table",
            moved_builds=1,
            dropped_types=("VIEW", "BASE TABLE"),
            expected_decision="renamed",
            expected_completed=True,
            expected_code="M101",
            expected_old_name_action="live",
        ),
        RecordedMovePreviewTestCase(
            description="a view whose move is recorded plans it done without its origin",
            header="materialized view",
            moved_builds=1,
            dropped_types=("VIEW", "BASE TABLE"),
            expected_decision="renamed",
            expected_completed=True,
            expected_code="M101",
            expected_old_name_action="live",
        ),
        RecordedMovePreviewTestCase(
            description="an incremental whose move is recorded plans it done without its origin",
            header=INCREMENTAL_MOVE_HEADER,
            moved_builds=1,
            dropped_types=("VIEW", "BASE TABLE"),
            expected_decision="done",
            expected_completed=True,
            expected_code="M101",
            expected_old_name_action="live",
        ),
        RecordedMovePreviewTestCase(
            description="a table whose move is recorded keeps its old-name view entry",
            header="materialized table",
            moved_builds=1,
            dropped_types=(),
            expected_decision="renamed",
            expected_completed=True,
            expected_code="M101",
            expected_old_name_action="live",
        ),
        RecordedMovePreviewTestCase(
            description="a built origin dropped before any move is recorded still stops the build",
            header="materialized table",
            moved_builds=0,
            dropped_types=("VIEW", "BASE TABLE"),
            expected_decision="origin_missing",
            expected_completed=False,
            expected_code="M102",
            expected_old_name_action=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_moved_model_when_the_location_previews_it_then_it_plans_its_move_and_old_name_as_live(
    test_case: RecordedMovePreviewTestCase, tmp_path: Path
) -> None:
    expected: tuple[str, bool, list[str]] = (
        test_case.expected_decision,
        test_case.expected_completed,
        [test_case.expected_code],
    )

    plans: list[tuple[str, bool, list[str], str, str | None]] = moved_model_plans(
        tmp_path,
        test_case.header,
        moved_builds=test_case.moved_builds,
        dropped_types=test_case.dropped_types,
    )

    assert (plans[0][:3], plans[0][4], plans[1]) == (
        expected,
        test_case.expected_old_name_action,
        plans[0],
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        PlanWakeTestCase(
            description="each plan of an idle location is claimed when it is queued",
            command=["build"],
            plans=3,
            expected_max_seconds=1.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_idle_location_when_a_person_asks_for_a_plan_then_it_is_planned_without_waiting_for_the_next_poll(
    test_case: PlanWakeTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # A plan slot that has just found no plan waits two seconds before it asks again, unless
    # the server tells the location a plan was queued.
    with job_settings_location(tmp_path, monkeypatch) as location:
        _ = preview(location, test_case.command)
        waits: list[float] = []
        for _ in range(test_case.plans):
            time.sleep(0.2)
            asked: float = time.monotonic()
            _ = preview(location, test_case.command)
            waits.append(time.monotonic() - asked)

    assert max(waits) < test_case.expected_max_seconds, (test_case.description, waits)


@pytest.mark.parametrize(
    "test_case",
    [
        PlanCopyCleanupTestCase(
            description="copies of exited processes go; live ones and older versions' shared copy stay",
            expected_removed=(".{dead}.json", ".{dead}.{dead}.0.tmp", ".{dead}.{dead}.0.pin"),
            expected_kept=(
                ".json",
                ".{live}.json",
                ".{live}.{live}.0.pin",
                "-2.{dead}.json",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_location_holding_a_plan_copy_when_it_stops_and_starts_then_it_leaves_no_copy_of_a_stopped_process(
    test_case: PlanCopyCleanupTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    temp: Path = tmp_path / "temp"
    temp.mkdir()
    log: Path = tmp_path / "location.log"
    started: datetime = datetime.now(UTC)
    with snapshot_api(tmp_path / "control") as api:
        command: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location-worker",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        environment: dict[str, str] = os.environ | {
            "SQLBUILD_LOCATION_TOKEN": api.bearer,
            "TMPDIR": str(temp),
        }
        prefix: str = f"sqlbuild-plan-copy-{api.location_id}-development"
        with location_process(
            command, log, tmp_path / "location.stdout", env=environment
        ) as served:
            _ = wait_for_generation(api, "development", 1, served, log)
            _ = wait_for_warehouse_sync_health(
                api,
                {"failure": None, "tables": ["catalog", "consumption", "fingerprints"]},
                served,
                log,
                after=started,
            )
            request_id: str = request_plan(
                tmp_path / "control/.sqlbuild/control.sqlite3", _SELECTION, {}
            )
            _ = wait_for_location_work(api, request_id, served, log)
            held: list[str] = sorted(path.name for path in temp.iterdir())
            held_by: int = served.pid
        left: list[str] = sorted(path.name for path in temp.iterdir())

        dead: subprocess.Popen[bytes] = subprocess.Popen([sys.executable, "-c", "pass"])
        _ = dead.wait()
        with subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"]) as live:
            names: dict[str, int] = {"dead": dead.pid, "live": live.pid}
            removed: list[str] = [
                prefix + name.format(**names) for name in test_case.expected_removed
            ]
            kept: list[str] = [prefix + name.format(**names) for name in test_case.expected_kept]
            for name in (*removed, *kept):
                _ = (temp / name).write_text("{}")
            with location_process(
                command, log, tmp_path / "location.stdout", env=environment
            ) as again:
                deadline: float = time.monotonic() + 60
                while (
                    any((temp / name).exists() for name in removed) and time.monotonic() < deadline
                ):
                    assert again.poll() is None, log.read_text()
                    time.sleep(0.2)
                remaining: list[str] = sorted(path.name for path in temp.iterdir())
            live.kill()

    assert held == [f"{prefix}.{held_by}.json"], log.read_text()
    assert left == [], test_case.description
    assert remaining == sorted(kept), test_case.description
