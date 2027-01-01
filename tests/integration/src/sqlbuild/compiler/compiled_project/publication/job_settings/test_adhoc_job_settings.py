"""A person's preview of a build naming a job applies the job's settings as the CLI and the run do."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    duckdb_rows,
    run_sqb,
    sqlite_rows,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings._test_types import (
    AdhocGroupRefusalTestCase,
    CompiledVarsTestCase,
    FrozenJobSelectorsTestCase,
    GroupAloneTestCase,
    GroupPreviewTestCase,
    InheritedSettingsTestCase,
    JobPreviewRunTestCase,
    LaunchedRerunTestCase,
    LoaderWarehouseTestCase,
    LocationWarehouseTestCase,
    NarrowedJobRunTestCase,
    OperatorRerunTestCase,
    PublishedJobRunTestCase,
    RefusedWordTestCase,
    SinkGroupPreviewTestCase,
    TypedWarehouseTestCase,
    WarehouseFailureTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings.helpers import (
    BAND_PROJECT_FILES,
    GROUP_PROJECT_FILES,
    JOB_PROJECT_FILES,
    LOADER_PROJECT_FILES,
    REPORTS_PROJECT_FILES,
    SOURCED_GROUP_FILES,
    STAGED_CUSTOMERS_FILES,
    UNBUILT_GROUP_FILES,
    WAREHOUSE_HOOK,
    WAREHOUSE_REFUSAL,
    JobSettingsLocation,
    adhoc_attempt,
    adhoc_run,
    band_job,
    cli_plan,
    dry_run,
    edited_worker_location,
    error_code,
    job_keys,
    job_run,
    job_settings_location,
    loader_warehouses,
    operator_check,
    operator_session,
    person_run,
    planned_actions,
    planned_members,
    preview,
    warehouse_switches,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

# The plan line naming the band function's own reason, not a model's.
FUNCTION_REFRESHED: re.Pattern[str] = re.compile(
    r"udf__order_band +sql udf\s*\n[^\n]*reason  full refresh"
)


@pytest.mark.parametrize(
    "test_case",
    [
        JobPreviewRunTestCase(
            description="a job's full refresh and vars rebuild its model in the preview and the run",
            command=("build", "--select", "job:refresh_job"),
            expected_actions={"orders": ("create_table", "full_refresh")},
            expected_job_keys={"full_refresh_jobs": ["refresh_job"]},
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(5,)],
        ),
        JobPreviewRunTestCase(
            description="a job's concurrency shows in the preview",
            command=("build", "--select", "job:limited_job"),
            expected_actions={"orders": ("incremental_append", "normal_incremental")},
            expected_job_keys={"job_concurrency": {"limited_job": 1}},
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(1,)],
        ),
        JobPreviewRunTestCase(
            description="a job's warehouse, which DuckDB cannot select, shows as not applied in the preview and the run builds",
            command=("build", "--select", "job:warehouse_job"),
            expected_actions={"orders": ("incremental_append", "query_changed")},
            expected_job_keys={
                "job_warehouses": {
                    "warehouse_job": {
                        "name": "REPORTS_XS",
                        "warehouse": None,
                        "not_applied": "duckdb has no warehouse",
                    }
                }
            },
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(1,), (5,)],
        ),
        JobPreviewRunTestCase(
            description="a job's changed reads consumption in the preview, as --changed does",
            command=("build", "--select", "job:changed_job"),
            expected_actions={"orders": ("incremental_append", "normal_incremental")},
            expected_job_keys={
                "changed": {
                    "counts": ["definition", "source_data"],
                    "reach": "all",
                    "runs": [],
                    "held_back": [],
                    "unchanged": ["model:orders"],
                }
            },
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(1,)],
        ),
        JobPreviewRunTestCase(
            description="--vars sets one variable and the job's other variable still applies",
            command=("build", "--select", "job:regional_job", "--vars", "region=south"),
            expected_actions={"orders": ("create_table", "full_refresh")},
            expected_job_keys={"full_refresh_jobs": ["regional_job"]},
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(5,)],
        ),
        JobPreviewRunTestCase(
            description="a build naming no job takes no job settings",
            command=("build", "--select", "orders"),
            expected_actions={"orders": ("incremental_append", "normal_incremental")},
            expected_job_keys={},
            expected_error_code=None,
            expected_run_status="success",
            expected_amounts=[(1,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_naming_a_job_when_a_person_previews_and_runs_it_then_both_apply_its_settings(
    test_case: JobPreviewRunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    command: list[str] = list(test_case.command)
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        previewed: dict[str, Any] = preview(location, command)
        planned: dict[str, Any] = cli_plan(location.project, command)
        run: dict[str, Any] = adhoc_run(location, command)
        log: str = location.log.read_text()
    assert (planned_actions(previewed), job_keys(previewed), error_code(previewed)) == (
        planned_actions(planned),
        job_keys(planned),
        error_code(planned),
    ), log
    assert planned_actions(previewed) == test_case.expected_actions, previewed
    assert job_keys(previewed) == test_case.expected_job_keys, previewed
    assert error_code(previewed) == test_case.expected_error_code, previewed
    assert run["status"] == test_case.expected_run_status, run
    assert (
        duckdb_rows(
            location.project / "warehouse.duckdb",
            "SELECT DISTINCT amount FROM orders ORDER BY amount",
        )
        == test_case.expected_amounts
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CompiledVarsTestCase(
            description="the recorded compile takes the job's variables --vars leaves to it",
            command=("build", "--select", "job:regional_job", "--vars", "region=south"),
            typed_command=(
                "build",
                "--select",
                "job:regional_job",
                "--vars",
                '{"amount": "5", "region": "south"}',
            ),
            expected_compiled=(True, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_leaving_variables_to_its_job_when_run_then_the_worker_records_the_compile_it_applied(
    test_case: CompiledVarsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        runs: list[dict[str, Any]] = [
            adhoc_run(location, list(command))
            for command in (test_case.command, test_case.typed_command)
        ]
    hashes: list[tuple[Any, ...]] = []
    for run in runs:
        hashes.extend(
            sqlite_rows(
                tmp_path / "control/.sqlbuild/control.sqlite3",
                "SELECT json_extract(payload, '$.change.change.node_hashes.\"model:orders\"'), "
                "(SELECT node_hash FROM sqb_snapshot_nodes WHERE node_key='model:orders' LIMIT 1) "
                f"FROM recall_events WHERE event_type='run_compiled' AND run_id='{run['run_id']}'",
            )
        )
    assert [run["status"] for run in runs] == ["success", "success"], runs
    assert len(hashes) == 2 and None not in hashes[0], hashes
    assert (
        hashes[0][0] == hashes[1][0],
        hashes[0][0] != hashes[0][1],
    ) == test_case.expected_compiled, hashes


@pytest.mark.parametrize(
    "test_case",
    [
        TypedWarehouseTestCase(
            description="a typed warehouse replaces the job's in the preview and the run",
            command=("build", "--select", "job:warehouse_job", "--warehouse", "BUILD_XS"),
            expected_preview=({"orders": ("incremental_append", "query_changed")}, {}, None),
            expected_run=("failed", WAREHOUSE_REFUSAL),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_typed_warehouse_and_a_job_warehouse_when_previewed_and_run_then_both_take_the_typed_one(
    test_case: TypedWarehouseTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    command: list[str] = list(test_case.command)
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        previewed: dict[str, Any] = preview(location, command)
        run: dict[str, Any] = adhoc_run(location, command)
    assert (
        planned_actions(previewed),
        job_keys(previewed),
        error_code(previewed),
    ) == test_case.expected_preview, previewed
    assert (run["status"], run["status_reason"]) == test_case.expected_run, run


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderWarehouseTestCase(
            description="a job's warehouse reaches its loader in the CLI and the ad-hoc run alike",
            command=("build", "--select", "job:loads_job", "job:customers_job"),
            expected_warehouses={"raw_inventory": "LOADS_WH"},
        ),
        LoaderWarehouseTestCase(
            description="a job's warehouse reaches a loader it selects as loader:, which no source declares",
            command=("build", "--select", "job:stage_job", "job:customers_job"),
            expected_warehouses={"stage_inventory": "STAGE_WH"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_holding_a_loader_when_a_person_runs_it_then_the_loader_runs_on_the_jobs_warehouse(
    test_case: LoaderWarehouseTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hook: Path = tmp_path / "warehouse-hook"
    hook.mkdir()
    _ = (hook / "sitecustomize.py").write_text(WAREHOUSE_HOOK)
    log: Path = tmp_path / "warehouses.log"
    environment: dict[str, str] = {"PYTHONPATH": str(hook), "WAREHOUSE_LOG": str(log)}
    for name, value in environment.items():
        monkeypatch.setenv(name, value)
    command: list[str] = list(test_case.command)
    location: JobSettingsLocation
    with job_settings_location(
        tmp_path, monkeypatch, LOADER_PROJECT_FILES, environment
    ) as location:
        _ = log.write_text("")
        built: subprocess.CompletedProcess[str] = run_sqb(
            location.project, "build", "--target", "development", "--select", *command[2:]
        )
        cli: dict[str, str] = loader_warehouses(log.read_text(), test_case.expected_warehouses)
        _ = log.write_text("")
        run: dict[str, Any] = adhoc_run(location, command)
        adhoc: dict[str, str] = loader_warehouses(log.read_text(), test_case.expected_warehouses)
    assert (built.returncode, run["status"], cli, adhoc) == (
        0,
        "success",
        test_case.expected_warehouses,
        test_case.expected_warehouses,
    ), (built.stderr, run)


@pytest.mark.parametrize(
    "test_case",
    [
        PublishedJobRunTestCase(
            description="a DuckDB job's warehouse is not applied and its published run builds",
            job_key="warehouse_job",
            expected_amounts=[(1,), (5,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_duckdb_job_naming_a_warehouse_when_its_published_job_runs_then_it_builds_with_the_name_not_applied(
    test_case: PublishedJobRunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        run: dict[str, Any] = job_run(location, test_case.job_key)
    assert (
        run["status"],
        duckdb_rows(
            location.project / "warehouse.duckdb",
            "SELECT DISTINCT amount FROM orders ORDER BY amount",
        ),
    ) == ("success", test_case.expected_amounts), run


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseFailureTestCase(
            description="on an adapter with warehouses, a job naming one its target lacks fails",
            job_key="warehouse_job",
            expected_error=(
                "error[C261]: orchestration/jobs/warehouse_job.toml:5:13: job warehouse_job "
                "names warehouse 'REPORTS_XS', which target development does not define"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_adapter_with_warehouses_when_a_job_names_one_its_target_lacks_then_the_build_fails_c261(
    test_case: WarehouseFailureTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hook: Path = tmp_path / "warehouse-hook"
    hook.mkdir()
    _ = (hook / "sitecustomize.py").write_text(WAREHOUSE_HOOK)
    monkeypatch.setenv("PYTHONPATH", str(hook))
    monkeypatch.setenv("WAREHOUSE_LOG", str(tmp_path / "warehouses.log"))
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=JOB_PROJECT_FILES)
    built: subprocess.CompletedProcess[str] = run_sqb(
        project, "build", "--target", "development", "--select", f"job:{test_case.job_key}"
    )
    assert (built.returncode, test_case.expected_error in built.stderr) == (1, True), built.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        LocationWarehouseTestCase(
            description="a typed --warehouse keeps a model off its own warehouse in the ad-hoc run",
            command=("build", "--select", "customers", "--warehouse", "loads"),
            expected_switches=set(),
        ),
        LocationWarehouseTestCase(
            description="without --warehouse the model switches to its own warehouse and back",
            command=("build", "--select", "customers"),
            expected_switches={"STAGE_WH", "HOME_WH"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_naming_a_warehouse_when_a_person_runs_it_then_a_typed_warehouse_wins(
    test_case: LocationWarehouseTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hook: Path = tmp_path / "warehouse-hook"
    hook.mkdir()
    _ = (hook / "sitecustomize.py").write_text(WAREHOUSE_HOOK)
    log: Path = tmp_path / "warehouses.log"
    environment: dict[str, str] = {"PYTHONPATH": str(hook), "WAREHOUSE_LOG": str(log)}
    for name, value in environment.items():
        monkeypatch.setenv(name, value)
    location: JobSettingsLocation
    with job_settings_location(
        tmp_path, monkeypatch, STAGED_CUSTOMERS_FILES, environment
    ) as location:
        _ = log.write_text("")
        run: dict[str, Any] = adhoc_run(location, list(test_case.command))
        switches: set[str] = set(warehouse_switches(log.read_text()))
    assert (run["status"], switches) == ("success", test_case.expected_switches), (
        test_case.description,
        run,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseFailureTestCase(
            description="a published job naming a warehouse whose variable is unset fails, naming both",
            job_key="warehouse_job",
            expected_error=(
                "error[P001]: targets.development.warehouses.reports references missing ENV "
                "variable 'SQB_EXAMPLE_REPORTS_WH'"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_published_job_naming_a_warehouse_whose_variable_is_unset_when_it_runs_then_it_fails_naming_both(
    test_case: WarehouseFailureTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hook: Path = tmp_path / "warehouse-hook"
    hook.mkdir()
    _ = (hook / "sitecustomize.py").write_text(WAREHOUSE_HOOK)
    log: Path = tmp_path / "warehouses.log"
    environment: dict[str, str] = {"PYTHONPATH": str(hook), "WAREHOUSE_LOG": str(log)}
    for name, value in environment.items():
        monkeypatch.setenv(name, value)
    monkeypatch.delenv("SQB_EXAMPLE_REPORTS_WH", raising=False)
    location: JobSettingsLocation
    with job_settings_location(
        tmp_path, monkeypatch, REPORTS_PROJECT_FILES, environment
    ) as location:
        _ = log.write_text("")
        run: dict[str, Any] = job_run(location, test_case.job_key)
        switches: list[str] = warehouse_switches(log.read_text())
        output: str = location.scheduler_log.read_text()
    assert (
        run["status"],
        test_case.expected_error in output,
        switches,
        duckdb_rows(location.project / "warehouse.duckdb", "SELECT DISTINCT amount FROM orders"),
    ) == ("failed", True, [], [(1,)]), (run, output)


@pytest.mark.parametrize(
    "test_case",
    [
        FrozenJobSelectorsTestCase(
            description="control: a job naming the function without full_refresh builds it as usual",
            settings="",
            worker_select="udf__order_band",
            expected_refreshed=False,
        ),
        FrozenJobSelectorsTestCase(
            description="a job naming the function gives it full_refresh",
            settings="full_refresh = true\n",
            worker_select="udf__order_band",
            expected_refreshed=True,
        ),
        FrozenJobSelectorsTestCase(
            description="a run keeps the function settings of its snapshot's select, not the worker's",
            settings="full_refresh = true\n",
            worker_select="+stg_orders",
            expected_refreshed=True,
        ),
        FrozenJobSelectorsTestCase(
            description="a snapshot select that only reaches the function keeps it unrefreshed",
            settings="full_refresh = true\n",
            worker_select="udf__order_band",
            expected_refreshed=False,
            published_select="+stg_orders",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_edited_after_its_run_froze_when_the_run_builds_then_its_snapshot_decides_function_settings(
    test_case: FrozenJobSelectorsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = {
        **BAND_PROJECT_FILES,
        "orchestration/jobs/band_job.toml": band_job(
            test_case.published_select, test_case.settings
        ),
    }
    worker_files: dict[str, str] = {
        "orchestration/jobs/band_job.toml": band_job(test_case.worker_select, test_case.settings)
    }
    location: JobSettingsLocation
    with edited_worker_location(tmp_path, monkeypatch, files, worker_files) as location:
        run: dict[str, Any] = job_run(location, "band_job")
        refreshed: bool = FUNCTION_REFRESHED.search(location.scheduler_log.read_text()) is not None
    assert (run["status"], refreshed) == ("success", test_case.expected_refreshed), run


SHARED_ONCE: dict[str, int] = {
    "migration_discoveries": 1,
    "object_key_builds": 5,
    "project_shape_builds": 0,
    "scope_graph_builds": 1,
    "scope_order_builds": 1,
}
"""A group plan's shared work when its members plan: one migration discovery, one build of the
project's execution graph and order, one plan key for each of its five nodes, and no source, so no
shapes to build."""


@pytest.mark.parametrize(
    "test_case",
    [
        GroupPreviewTestCase(
            description="members naming one function on different warehouses preview one by one",
            command=("build", "--select", "job_group:nightly_job_group"),
            unbuilt={},
            expected_cli_error="S027",
            expected_members=[
                ("seeds_job", 0, ["raw_orders"], None),
                ("orders_job", 1, ["orders"], "ORDERS_WH"),
                ("refunds_job", 1, ["refunds"], "REFUNDS_WH"),
                ("reports_job", 2, ["order_summary"], None),
            ],
            expected_member_errors=[None, None, None, None],
            project_jobs=4,
            expected_gate_builds=1,
            expected_shared_work=SHARED_ONCE,
        ),
        GroupPreviewTestCase(
            description="members dealt across two slots do the shared work once per runtime, not per member",
            command=("build", "--select", "job_group:nightly_job_group"),
            unbuilt={},
            expected_cli_error="S027",
            expected_members=[
                ("seeds_job", 0, ["raw_orders"], None),
                ("orders_job", 1, ["orders"], "ORDERS_WH"),
                ("refunds_job", 1, ["refunds"], "REFUNDS_WH"),
                ("reports_job", 2, ["order_summary"], None),
            ],
            expected_member_errors=[None, None, None, None],
            project_jobs=4,
            expected_gate_builds=1,
            expected_shared_work=SHARED_ONCE,
            plan_slots=2,
        ),
        GroupPreviewTestCase(
            description="a narrowed group previews only the members the narrowing keeps",
            command=("build", "--select", "job_group:nightly_job_group,raw_orders"),
            unbuilt={},
            expected_cli_error=None,
            expected_members=[("seeds_job", 0, ["raw_orders"], None)],
            expected_member_errors=[None],
            project_jobs=4,
            expected_gate_builds=1,
            expected_shared_work=SHARED_ONCE,
        ),
        GroupPreviewTestCase(
            description="a later stage counts what the member it waits for builds first",
            command=("build", "--select", "job_group:late_job_group"),
            unbuilt=UNBUILT_GROUP_FILES,
            expected_cli_error=None,
            expected_members=[
                ("late_orders_job", 0, ["late_orders"], None),
                ("late_summary_job", 1, ["late_summary"], None),
            ],
            expected_member_errors=[None, None],
            project_jobs=5,
            expected_gate_builds=1,
            expected_shared_work={**SHARED_ONCE, "object_key_builds": 7},
        ),
        GroupPreviewTestCase(
            description="a later stage whose builder is narrowed away still misses it",
            command=("build", "--select", "job_group:late_job_group,late_summary"),
            unbuilt=UNBUILT_GROUP_FILES,
            expected_cli_error="S301",
            expected_members=[("late_summary_job", 1, [], None)],
            expected_member_errors=["S301"],
            project_jobs=5,
            expected_gate_builds=0,
            expected_shared_work=dict.fromkeys(SHARED_ONCE, 0),
        ),
        GroupPreviewTestCase(
            description="members checking source bindings build the project's shapes once",
            command=("build", "--select", "job_group:nightly_job_group"),
            unbuilt=SOURCED_GROUP_FILES,
            expected_cli_error="S027",
            expected_members=[
                ("seeds_job", 0, ["raw_orders"], None),
                ("orders_job", 1, ["orders", "sourced_orders"], "ORDERS_WH"),
                ("refunds_job", 1, ["refunds", "sourced_refunds"], "REFUNDS_WH"),
                ("reports_job", 2, ["order_summary"], None),
            ],
            expected_member_errors=[None, None, None, None],
            project_jobs=4,
            expected_gate_builds=1,
            expected_shared_work={**SHARED_ONCE, "object_key_builds": 8, "project_shape_builds": 1},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_whose_members_set_different_warehouses_when_previewed_then_each_member_plans_alone(
    test_case: GroupPreviewTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    command: list[str] = list(test_case.command)
    monkeypatch.setenv("SQLBUILD_CONTROL_PLAN_SLOTS", str(test_case.plan_slots))
    location: JobSettingsLocation
    with job_settings_location(
        tmp_path, monkeypatch, GROUP_PROJECT_FILES, unbuilt=test_case.unbuilt
    ) as location:
        checked: dict[str, Any] = dry_run(location, command)
        previewed: dict[str, Any] = preview(location, command)
        planned: dict[str, Any] = cli_plan(location.project, command)
        log: str = location.log.read_text()
    assert (checked["error"], checked["launchable"]) == (None, False), checked
    assert error_code(planned) == test_case.expected_cli_error, planned
    members: list[tuple[str, int, list[str], str | None]] = planned_members(previewed)
    assert members == test_case.expected_members, (previewed, log)
    errors: list[str | None] = [error_code(member["document"]) for member in previewed["members"]]
    assert errors == test_case.expected_member_errors, previewed
    work: list[dict[str, int]] = [
        member["document"].get("timings", {}).get("work", {}) for member in previewed["members"]
    ]
    resolutions: int = sum(counts.get("job_selection_resolutions", 0) for counts in work)
    gate_builds: int = sum(counts.get("execution_gate_edge_builds", 0) for counts in work)
    # Shared across the members each runtime plans: each job resolves once per runtime, plus one
    # per member; a member that fails before planning resolves none. Members dealt across idle
    # slots may plan in up to `plan_slots` runtimes, never one per member.
    runtimes: int = test_case.plan_slots
    assert resolutions <= runtimes * test_case.project_jobs + len(work), work
    assert (resolutions > 0) == (test_case.expected_gate_builds > 0), work
    expected_gate_builds: int = test_case.expected_gate_builds
    assert expected_gate_builds <= gate_builds <= runtimes * expected_gate_builds, work
    shared: dict[str, int] = dict.fromkeys(test_case.expected_shared_work, 0)
    for counts in work:
        for name in shared:
            shared[name] += counts.get(name, 0)
    expected: dict[str, int] = test_case.expected_shared_work
    assert all(expected[name] <= shared[name] <= runtimes * expected[name] for name in shared), work


@pytest.mark.parametrize(
    "test_case",
    [
        GroupAloneTestCase(
            description="members sharing the project's graph plan as their jobs do alone",
            command=("build", "--select", "job_group:nightly_job_group"),
            expected_jobs=["seeds_job", "orders_job", "refunds_job", "reports_job"],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_preview_when_its_members_share_work_then_each_plans_as_its_job_alone(
    test_case: GroupAloneTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch, GROUP_PROJECT_FILES, unbuilt={}) as location:
        group: dict[str, Any] = preview(location, list(test_case.command))
        alone: list[dict[str, Any]] = [
            preview(location, ["build", "--select", f"job:{job}"])
            for job in test_case.expected_jobs
        ]
    assert [member["job"] for member in group["members"]] == test_case.expected_jobs, group
    in_group: list[dict[str, Any]] = [member["document"] for member in group["members"]]
    document: dict[str, Any]
    for document in [*in_group, *alone]:
        _ = document.pop("timings", None)
    assert in_group == alone


SINK_GROUP_FILES: dict[str, str] = {
    **GROUP_PROJECT_FILES,
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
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
        'SELECT __udf("udf__id_band")(id) AS id FROM __seed("raw_orders")\n'
    ),
    "orchestration/jobs/orders_job.toml": (
        'name = "orders_job"\ndescription = "Orders, served but not archived."\n'
        'select = "kind:function orders"\nexclude = "sink:orders.archive"\n'
    ),
}
"""The group project whose orders model has two sinks, one of which its member job leaves out."""


@pytest.mark.parametrize(
    "test_case",
    [
        SinkGroupPreviewTestCase(
            description="a member job excluding one of its model's two sinks plans only the other",
            command=("build", "--select", "job_group:nightly_job_group"),
            expected_sinks={
                "reports_job": [],
                "seeds_job": [],
                "orders_job": ["orders.serving"],
                "refunds_job": [],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_member_leaving_out_one_of_its_models_sinks_when_previewed_then_it_plans_only_the_other(
    test_case: SinkGroupPreviewTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQB_TEST_SINK_ROOT", str(tmp_path / "delivered"))
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch, SINK_GROUP_FILES, unbuilt={}) as location:
        group: dict[str, Any] = preview(location, list(test_case.command))
    sinks: dict[str, list[str]] = {}
    errors: list[str | None] = []
    for member in group["members"]:
        planned: list[dict[str, Any]] = member["document"].get("sinks", [])
        sinks[member["job"]] = [sink["name"] for sink in planned]
        errors.append(error_code(member["document"]))
    assert sinks == test_case.expected_sinks, group
    assert errors == [None] * len(test_case.expected_sinks), group


TWO_GROUP_FILES: dict[str, str] = {
    **GROUP_PROJECT_FILES,
    "orchestration/job_groups/nightly_refunds_job_group.toml": (
        'name = "nightly_refunds_job_group"\ndescription = "Refunds alone."\n'
        'jobs = ["refunds_job"]\n'
    ),
}
"""The group project with a second group, so a `job_group:` pattern can match two groups."""


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocGroupRefusalTestCase(
            description="one group, however spelled, plans per member and refuses the launch",
            commands=(
                ("build", "--select", "job_group:nightly_job_group"),
                ("build", "--select", "job_group:nightly_job_group", "--warehouse", "BUILD_XS"),
                ("build", "--select", "job_group:nightly_job_group,orders"),
                (
                    "build",
                    "--select",
                    "job_group:nightly_job_group",
                    "--select",
                    "job_group:nightly_job_group",
                ),
                ("build", "-sjob_group:nightly_job_group"),
                ("build", "--select", "orders,job_group:nightly_job_group"),
                ("build", "nightly_job_group"),
                ("build", "--select", "job_group:nightly_job*"),
            ),
            expected_error_code="",
            expected_launchable=False,
            expected_permission_code="S028:",
            expected_launch_status=400,
        ),
        AdhocGroupRefusalTestCase(
            description="two groups, or a group beside another selector, are refused outright",
            commands=(
                ("build", "--select", "job_group:nightly_*"),
                ("build", "--select", "job_group:nightly_job_group", "order_summary"),
            ),
            expected_error_code="S028:",
            expected_launchable=False,
            expected_permission_code="",
            expected_launch_status=400,
        ),
        AdhocGroupRefusalTestCase(
            description="a build naming one member job still launches ad hoc",
            commands=(("build", "--select", "job:orders_job"),),
            expected_error_code="",
            expected_launchable=True,
            expected_permission_code="",
            expected_launch_status=200,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_resolving_to_a_job_group_when_launched_ad_hoc_then_it_is_refused_s028_and_the_group_run_still_runs(
    test_case: AdhocGroupRefusalTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch, TWO_GROUP_FILES) as location:
        attempts: list[tuple[list[str], dict[str, Any], tuple[int, dict[str, Any]]]] = [
            (
                list(command),
                dry_run(location, list(command)),
                adhoc_attempt(location, list(command)),
            )
            for command in test_case.commands
        ]
        group: dict[str, Any] = job_run(location, "nightly_job_group")
    for command, checked, (status, launched) in attempts:
        error: str = checked["error"] or ""
        reason: str = next((first["reason"] for first in checked["permissions"][:1]), None) or ""
        assert (error[:5], checked["launchable"], reason[:5]) == (
            test_case.expected_error_code,
            test_case.expected_launchable,
            test_case.expected_permission_code,
        ), f"{command}: {checked}"
        assert (status, launched.get("error") or "") == (
            test_case.expected_launch_status,
            error or reason,
        ), f"{command}: {launched}"
    assert group["status"] == "success", group


# A run read names the variables a run set to everyone, and shows their values only to a person
# with view.sql; an installation token is no such person. The warehouse gets the values either way.
FIRST_COMMAND: tuple[str, ...] = (
    "build",
    "--select",
    "orders",
    "--vars",
    '{"amount": "5"}',
    "--full-refresh",
)
WITHHELD_FIRST_COMMAND: tuple[str, ...] = (
    "build",
    "--select",
    "orders",
    "--vars",
    '{"amount":"[REDACTED]"}',
    "--full-refresh",
)
NAMED_AMOUNT: list[dict[str, Any]] = [{"name": "amount"}]


@pytest.mark.parametrize(
    "test_case",
    [
        InheritedSettingsTestCase(
            description="a rerun naming a past run runs with that run's vars and full refresh",
            first=FIRST_COMMAND,
            rerun_flags=(),
            expected_settings={"full_refresh": True},
            expected_variables=[{"name": "amount", "value": "5"}],
            expected_amounts=[(5,)],
        ),
        InheritedSettingsTestCase(
            description="a typed var overrides the run's and its full refresh still applies",
            first=FIRST_COMMAND,
            rerun_flags=("--vars", '{"amount": "9"}'),
            expected_settings={"full_refresh": True},
            expected_variables=[{"name": "amount", "value": "9"}],
            expected_amounts=[(9,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_past_run_launched_with_settings_when_a_person_reruns_it_then_the_rerun_starts_from_them(
    test_case: InheritedSettingsTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        first: dict[str, Any] = adhoc_run(location, list(test_case.first))
        command: list[str] = ["build", "--select", f"run:{first['run_id']}", *test_case.rerun_flags]
        checked: dict[str, Any] = dry_run(location, command)
        rerun: dict[str, Any] = adhoc_run(location, command)
        as_admin: dict[str, Any] = person_run(location, first["run_id"], location.session)
        as_operator: dict[str, Any] = person_run(
            location, first["run_id"], operator_session(location, tmp_path / "control")
        )
        amounts: list[tuple[Any, ...]] = duckdb_rows(
            location.project / "warehouse.duckdb",
            "SELECT DISTINCT amount FROM orders ORDER BY amount",
        )
    assert (first["status"], rerun["status"]) == ("success", "success"), rerun
    assert (checked["settings"], checked["variables"], rerun["settings"], rerun["variables"]) == (
        test_case.expected_settings,
        test_case.expected_variables,
        test_case.expected_settings,
        NAMED_AMOUNT,
    ), (checked, rerun)
    assert (tuple(as_admin["command"]), as_admin["variables"]) == (
        FIRST_COMMAND,
        [{"name": "amount", "value": "5"}],
    ), as_admin
    assert [(tuple(run["command"]), run["variables"]) for run in (as_operator, first)] == [
        (WITHHELD_FIRST_COMMAND, NAMED_AMOUNT),
        (WITHHELD_FIRST_COMMAND, NAMED_AMOUNT),
    ], (as_operator, first)
    assert amounts == test_case.expected_amounts


@pytest.mark.parametrize(
    "test_case",
    [
        OperatorRerunTestCase(
            description="an Operator reruns a job run with the settings it ran with under run.rerun",
            job="limited_job",
            flags=(),
            expected_settings={"concurrency": 1},
            expected_variables=[],
            expected_permissions=[("run.rerun", True)],
        ),
        OperatorRerunTestCase(
            description="an Operator reruns a job run with --no-inherit under run.rerun, and its job's own settings apply",
            job="limited_job",
            flags=("--no-inherit",),
            expected_settings={"concurrency": 1},
            expected_variables=[],
            expected_permissions=[("run.rerun", True)],
        ),
        OperatorRerunTestCase(
            description="an Operator's rerun of a job that rewrites history still needs run.rewrite_history",
            job="refresh_job",
            flags=(),
            expected_settings={"full_refresh": True},
            expected_variables=NAMED_AMOUNT,
            expected_permissions=[("run.rerun", True), ("run.rewrite_history", False)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_run_with_settings_when_an_operator_reruns_it_then_run_rerun_decides(
    test_case: OperatorRerunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        run: dict[str, Any] = job_run(location, test_case.job)
        checked: dict[str, Any] = operator_check(
            location, tmp_path / "control", run["run_id"], test_case.flags
        )
    decided: list[tuple[str, bool]] = [
        (permission["action"], permission["allowed"]) for permission in checked["permissions"]
    ]
    assert (checked["error"], checked["settings"], checked["variables"], decided) == (
        None,
        test_case.expected_settings,
        test_case.expected_variables,
        test_case.expected_permissions,
    ), checked


@pytest.mark.parametrize(
    "test_case",
    [
        LaunchedRerunTestCase(
            description="vars a person added when launching the job need run.vars, as if typed now",
            launch=("build", "--select", "job:limited_job", "--vars", '{"amount": "7"}'),
            expected_settings={},
            expected_variables=NAMED_AMOUNT,
            expected_permissions=[("run.adhoc", False), ("run.vars", False)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_run_a_person_launched_with_extra_settings_when_an_operator_reruns_it_then_they_need_their_permissions(
    test_case: LaunchedRerunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        run: dict[str, Any] = adhoc_run(location, list(test_case.launch))
        checked: dict[str, Any] = operator_check(location, tmp_path / "control", run["run_id"], ())
    decided: list[tuple[str, bool]] = [
        (permission["action"], permission["allowed"]) for permission in checked["permissions"]
    ]
    assert (checked["settings"], checked["variables"], decided) == (
        test_case.expected_settings,
        test_case.expected_variables,
        test_case.expected_permissions,
    ), checked


@pytest.mark.parametrize(
    "test_case",
    [
        NarrowedJobRunTestCase(
            description="a job run narrowed to two past runs' nodes takes neither run's settings",
            job="limited_job",
            expected_status="success",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_runs_of_a_job_when_a_run_of_it_is_narrowed_to_both_then_it_runs(
    test_case: NarrowedJobRunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        first: dict[str, Any] = job_run(location, test_case.job)
        second: dict[str, Any] = job_run(location, test_case.job)
        narrowed: dict[str, Any] = job_run(
            location, test_case.job, (f"run:{first['run_id']}", f"run:{second['run_id']}")
        )
    assert narrowed["status"] == test_case.expected_status, narrowed


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedWordTestCase(
            description="a named job's refused comma part",
            command=("build", "-s", "job:limited_job,zzz"),
            expected_location={"word": 2, "token": "job:limited_job,zzz", "start": 16, "end": 19},
        ),
        RefusedWordTestCase(
            description="a flag ad-hoc runs refuse",
            command=("build", "-s", "orders", "--target", "production"),
            expected_location={"word": 3, "token": "--target", "start": 0, "end": 8},
        ),
        RefusedWordTestCase(
            description="an unknown flag",
            command=("build", "--everything"),
            expected_location={"word": 1, "token": "--everything", "start": 0, "end": 12},
        ),
        RefusedWordTestCase(
            description="a refusal of the whole selection names no word",
            command=("seed", "--select", "orders"),
            expected_location=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_refused_command_when_a_person_dry_runs_it_then_the_refused_word_is_located(
    test_case: RefusedWordTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch) as location:
        check: dict[str, Any] = dry_run(location, list(test_case.command))
    assert check["error"] is not None, check
    assert check.get("error_location") == test_case.expected_location, check["error"]
