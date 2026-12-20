"""Cases of an ad-hoc build that names a job, previewed and run through `sqb server`."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True)
class JobPreviewRunTestCase:
    description: str
    command: tuple[str, ...]
    expected_actions: dict[str, tuple[str, str]]
    expected_job_keys: dict[str, Any]
    expected_error_code: str | None
    expected_run_status: str
    expected_amounts: list[tuple[int]]


@dataclass(frozen=True)
class TypedWarehouseTestCase:
    description: str
    command: tuple[str, ...]
    expected_preview: tuple[dict[str, tuple[str, str]], dict[str, Any], str | None]
    expected_run: tuple[str, str]


@dataclass(frozen=True)
class LoaderWarehouseTestCase:
    description: str
    command: tuple[str, ...]
    expected_warehouses: dict[str, str]


@dataclass(frozen=True)
class LocationWarehouseTestCase:
    description: str
    command: tuple[str, ...]
    expected_switches: set[str]


@dataclass(frozen=True)
class PublishedJobRunTestCase:
    description: str
    job_key: str
    expected_amounts: list[tuple[int]]


@dataclass(frozen=True)
class CompiledVarsTestCase:
    description: str
    # A build whose --vars leave some of its job's variables to the job.
    command: tuple[str, ...]
    # The same build with every applied variable typed out.
    typed_command: tuple[str, ...]
    # Whether the run's recorded compile equals the typed build's, and differs from the published.
    expected_compiled: tuple[bool, bool]


@dataclass(frozen=True)
class FrozenJobSelectorsTestCase:
    description: str
    # The published job's settings, and its select in the workers' newer copy of the project.
    settings: str
    worker_select: str
    expected_refreshed: bool
    published_select: str = "udf__order_band"


@dataclass(frozen=True)
class WarehouseFailureTestCase:
    description: str
    job_key: str
    expected_error: str


@dataclass(frozen=True)
class StalledWorkTestCase:
    description: str
    kind: str
    expected_step: str
    limit_seconds: int
    expected_failure: str


@dataclass(frozen=True)
class GroupPreviewTestCase:
    description: str
    command: tuple[str, ...]
    unbuilt: dict[str, str]
    expected_cli_error: str | None
    expected_members: list[tuple[str, int, list[str], str | None]]
    expected_member_errors: list[str | None]
    # One preview resolves each of the project's jobs, and each member's pinned selection, at most
    # once, and builds the gate edges once if any member plans.
    project_jobs: int
    expected_gate_builds: int
    # The project-wide work the members share, summed over them: once per group, not per member.
    expected_shared_work: dict[str, int]
    # The location's plan slots: a group plan deals its members across the idle ones, each runtime
    # doing the shared work once for its share, so the counts above hold once per runtime.
    plan_slots: int = 1


@dataclass(frozen=True)
class SinkGroupPreviewTestCase:
    description: str
    command: tuple[str, ...]
    # Each member's planned sinks, by its job.
    expected_sinks: dict[str, list[str]]


@dataclass(frozen=True)
class GroupAloneTestCase:
    description: str
    command: tuple[str, ...]
    # The members' jobs, in the group's order, each also previewed alone.
    expected_jobs: list[str]


@dataclass(frozen=True)
class AdhocGroupRefusalTestCase:
    description: str
    # Every spelling here gets the same dry run and launch.
    commands: tuple[tuple[str, ...], ...]
    # The start of the dry run's error: "S028:" when it refuses the whole selection.
    expected_error_code: str
    expected_launchable: bool
    # The start of the launching permission's reason: "S028:" when the dry run still plans one
    # group member by member and refuses only launching it.
    expected_permission_code: str
    # The ad-hoc launch's HTTP status; a refusal's body repeats the dry run's text exactly.
    expected_launch_status: int


@dataclass(frozen=True)
class NarrowedJobRunTestCase:
    description: str
    job: str
    expected_status: str


@dataclass(frozen=True)
class LaunchedRerunTestCase:
    description: str
    # The person's build naming a job whose run the Operator reruns.
    launch: tuple[str, ...]
    expected_settings: dict[str, Any]
    # The dry run's variables, as an Operator without view.sql reads them.
    expected_variables: list[dict[str, Any]]
    # Each permission the check decides, as (action, allowed).
    expected_permissions: list[tuple[str, bool]]


@dataclass(frozen=True)
class OperatorRerunTestCase:
    description: str
    # The published job whose run the Operator reruns.
    job: str
    # The options after `build --select run:<id>`.
    flags: tuple[str, ...]
    expected_settings: dict[str, Any]
    # The dry run's variables, as an Operator without view.sql reads them.
    expected_variables: list[dict[str, Any]]
    # Each permission the check decides, as (action, allowed).
    expected_permissions: list[tuple[str, bool]]


@dataclass(frozen=True)
class InheritedSettingsTestCase:
    description: str
    first: tuple[str, ...]
    rerun_flags: tuple[str, ...]
    expected_settings: dict[str, Any]
    # The rerun's dry run's variables, as an administrator with view.sql reads them.
    expected_variables: list[dict[str, Any]]
    expected_amounts: list[tuple[int]]


@dataclass(frozen=True)
class AdhocJobGroupTestCase:
    description: str
    command: tuple[str, ...]
    expected_kind: str
    expected_job_key: str | None
    expected_narrowing: dict[str, list[str]] | None
    # Each member run's job and outcome, in the order they started.
    expected_members: list[tuple[str, str]]
    expected_status: str


@dataclass(frozen=True)
class AdhocGroupRerunTestCase:
    description: str
    command: tuple[str, ...]
    # The nodes of the group run the rerun API is asked to run again.
    nodes: list[str]
    expected_status: str
    # Each member run of the rerun's job and outcome, in the order they started.
    expected_members: list[tuple[str, str]]


@dataclass(frozen=True)
class RefusedWordTestCase:
    description: str
    command: tuple[str, ...]
    # The refused word's index in the command, the word, and its UTF-16 range; None when no word.
    expected_location: dict[str, Any] | None
