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
    # The project's jobs, when a member plans: one preview resolves each job's selection, and each
    # member's pinned selection, at most once, and builds the gate edges once.
    project_jobs: int | None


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
