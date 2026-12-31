"""Publication cases and isolated server credentials."""

import signal
import sqlite3
from collections.abc import Callable
from contextlib import AbstractContextManager
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from subprocess import Popen
from typing import Any, Literal, NamedTuple


class SnapshotApi(NamedTuple):
    url: str
    location_id: str
    bearer: str

    def __repr__(self) -> str:
        return f"SnapshotApi(url={self.url!r}, location_id={self.location_id!r}, bearer=<redacted>)"


class RestartableControl(NamedTuple):
    api: SnapshotApi
    database: str
    restart: Callable[[Callable[[], object]], None]


class ClaimedWorker(NamedTuple):
    run_id: str
    claim_id: str
    bearer: str


class ServedCopy(NamedTuple):
    """A location serving a project whose first warehouse sync completed."""

    api: SnapshotApi
    location: Popen[bytes]
    control: Path
    log: Path


class ScheduledWorker(NamedTuple):
    api: SnapshotApi
    project: Path
    control_store: Path
    process: Popen[bytes]
    log: Path
    docker: "DockerLocation | None" = None


class DockerLocation(NamedTuple):
    image_id: str
    container: str
    socket: Path


class WorkerDeployment(NamedTuple):
    kind: str
    configuration: dict[str, Any]
    publication_arguments: tuple[str, ...] = ()
    docker: DockerLocation | None = None


@dataclass(frozen=True)
class SnapshotPublicationTestCase:
    description: str
    target: str
    expected_generation: int
    expected_nodes: frozenset[str]


@dataclass(frozen=True)
class DatabaseFileSpellingTestCase:
    """A second spelling of the development target's DuckDB file, maybe through the `alias` link."""

    description: str
    other_spelling: str
    expected_distinct_hosts: int


@dataclass(frozen=True)
class PlainHttpWarningTestCase:
    description: str
    host: str
    expected_warnings: int


@dataclass(frozen=True)
class RetainedBaselineTestCase:
    description: str
    expected_selection: list[str]
    expected_hashed_nodes: frozenset[str]


@dataclass(frozen=True)
class SnapshotWorkerTestCase:
    description: str
    model_file: str
    model_sql: str
    """The model file's contents once the project changed after the snapshot was published."""
    expected_reason: str


@dataclass(frozen=True)
class LocationReloadTestCase:
    description: str
    target: str
    expected_generation: int
    expected_stop_code: int
    database: str
    expected_connection: bool


@dataclass(frozen=True)
class LocationShutdownTestCase:
    description: str
    signal: int
    expected_exit_code: int
    minimum_heartbeats: int
    blocked_command: str


@dataclass(frozen=True)
class LocationDatabaseTestCase:
    description: str
    database: str
    expected_generation: int
    connection_toml: str


@dataclass(frozen=True)
class WorkRefusalRestartTestCase:
    description: str
    forget_instance: bool
    expected_refusals: int


@dataclass(frozen=True)
class LocationWorkTestCase:
    description: str
    database: str
    expected_connection: bool


@dataclass(frozen=True)
class WorkerExecutionTestCase:
    description: str
    model_sql: str
    warehouse_query: str
    expected_status: str
    expected_rows: list[tuple[str | int | bool | None, ...]]
    expected_node_count: int = 1
    # Node counts by status when the nodes don't all share the run's status.
    expected_node_counts: dict[str, int] | None = None
    expected_origin: Literal["manual", "schedule", "sensor"] = "manual"
    files: dict[str, str] = field(default_factory=dict)
    # The job written before `files`, which the worker queues once its scheduler starts; cases
    # that declare their own jobs set it to {}.
    default_job_files: dict[str, str] = field(
        default_factory=lambda: {
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
            ),
        }
    )
    # Jobs and groups of `files` queued once the scheduler starts, as a person's runs, in order.
    # Only schedule tests schedule their jobs, so no test depends on the time of day.
    queued: tuple[str, ...] = ()
    files_after_publication: dict[str, str] = field(default_factory=dict)
    store_setup: str = ""
    store_edit: Callable[[sqlite3.Connection], None] = lambda _: None
    pools: dict[str, int] = field(default_factory=dict)
    launcher: Literal["native", "uncooperative", "docker"] = "native"
    # A Docker sandbox worker's [sandbox_workers.docker.run] settings and the worker HostConfig
    # they produce.
    launcher_settings: dict[str, Any] = field(default_factory=dict)
    expected_host_config: dict[str, Any] = field(default_factory=dict)
    warehouse_setup: Callable[[Path], None] = lambda _: None
    # Each run node as (key, status, error code, skipped because of, error message).
    expected_run_nodes: list[tuple[str, str, str | None, str | None, str | None]] = field(
        default_factory=list
    )
    # Whether the build compiles again instead of planning from the compile the worker verified.
    expected_compiles_again: bool = False
    # Each failed run node as (key, the phase its worker reported it failed in).
    expected_failed_phases: list[tuple[str, str | None]] = field(default_factory=list)


@dataclass(frozen=True)
class NodeResultsTestCase(WorkerExecutionTestCase):
    description: str
    # Each run node as (key, status, rows affected, table rows, rows so far, skipped because of).
    expected_node_results: list[tuple[str, str, int | None, int | None, int | None, str | None]] = (
        field(default_factory=list)
    )


@dataclass(frozen=True)
class FailedNodeReasonTestCase(WorkerExecutionTestCase):
    description: str
    # Each failed run node as (key, error message up to its traceback place, phase).
    expected_failures: list[tuple[str, str, str | None]] = field(default_factory=list)


@dataclass(frozen=True)
class NodeWarningsTestCase(WorkerExecutionTestCase):
    description: str
    # Each run node as (key, status, warning count, its warnings, each cut at " in SQL;").
    expected_warnings: list[tuple[str, str, int, list[str]]] = field(default_factory=list)


@dataclass(frozen=True)
class CheckResultsTestCase(WorkerExecutionTestCase):
    description: str
    # Each attached check the run reported, as (key, status).
    expected_checks: list[tuple[str, str]] = field(default_factory=list)


@dataclass(frozen=True)
class ClaimedLoadTestCase(WorkerExecutionTestCase):
    description: str
    expected_write_set: frozenset[str] = frozenset()


@dataclass(frozen=True)
class UnclaimedLoadTestCase:
    description: str
    files: dict[str, str]
    store_edit: Callable[[sqlite3.Connection], None]
    refused_writer: str
    expected_write_set: frozenset[str]


@dataclass(frozen=True)
class CheckExecutionTestCase(WorkerExecutionTestCase):
    description: str
    expected_check_outcome: str = "success"


@dataclass(frozen=True)
class RunOutputTestCase(WorkerExecutionTestCase):
    description: str
    expected_lines: int = 0
    expected_error_lines: list[int] = field(default_factory=list)
    expected_logs: list[tuple[str, str, str]] = field(default_factory=list)


@dataclass(frozen=True)
class RecallDeliveryTestCase(WorkerExecutionTestCase):
    description: str
    # Copies of each of the run's worker invocations in the target's store once delivery settles.
    expected_copies: int = 1
    # The store file's mode while delivery is blocked: 0o444 refuses writes, 0o000 reads too.
    blocked_mode: int = 0o444
    # The group's member jobs, each of whose runs the store receives.
    expected_members: tuple[str, ...] = ()
    # Seconds between the worker's Recall heartbeats; a heartbeat declares it abandoned after three.
    heartbeat_seconds: str = "30"
    # Invocations the store holds with a header written from their first heartbeat.
    expected_incomplete: int = 0
    # Recall tables whose rows of one worker invocation are deleted on the server, as a worker
    # killed before writing them leaves it.
    removed: tuple[str, ...] = ("recall_invocations",)


@dataclass(frozen=True)
class NulLogTestCase(WorkerExecutionTestCase):
    description: str
    backend: Literal["sqlite", "postgres"] = "sqlite"
    expected_logs: list[tuple[str, str]] = field(default_factory=list)


@dataclass(frozen=True)
class PhaseEventsTestCase(WorkerExecutionTestCase):
    description: str
    backend: Literal["sqlite", "postgres"] = "sqlite"
    # Each phase in order up to the first node event, and whether it reports a duration.
    expected_phases: tuple[tuple[str, bool], ...] = ()
    # What the planned phase says the plan runs.
    expected_planned: str = ""


@dataclass(frozen=True)
class SinkDeliveryTestCase(WorkerExecutionTestCase):
    description: str
    # Each sink's name, and whether it failed every event it accepted.
    expected_sinks: tuple[tuple[str, bool], ...] = ()


@dataclass(frozen=True)
class NulFailureTestCase(WorkerExecutionTestCase):
    description: str
    backend: Literal["sqlite", "postgres"] = "sqlite"
    expected_error_end: str = ""


@dataclass(frozen=True, kw_only=True)
class PersonJourneyTestCase(WorkerExecutionTestCase):
    description: str
    default_role: Literal["none", "viewer"]
    expected_metadata_access: Callable[[], AbstractContextManager[Any]]


@dataclass(frozen=True)
class GroupExecutionTestCase(WorkerExecutionTestCase):
    description: str
    # The group is scheduled: this is the worker tests' schedule test.
    expected_origin: Literal["manual", "schedule", "sensor"] = "schedule"
    expected_child_statuses: dict[str, tuple[str, ...]] = field(default_factory=dict)
    # model:totals in marts_job as (status, skipped because of); None when marts_job leaves it out.
    expected_totals: tuple[str, str | None] | None = ("skipped", "model:broken_orders")
    expected_marts_started: bool = True
    # How staging_job's status reason starts: a failed run names the node that failed.
    expected_staging_reason: str = "model:broken_orders failed"
    # Python run at the start of every worker and build process, such as an injected failure.
    sitecustomize: str = ""
    # staging_job's nodes as (key, status, failed phase, error message), when the case checks them.
    expected_staging_nodes: list[tuple[str, str, str | None, str | None]] | None = None
    # model:broken_orders in staging_job; None when it follows the group's outcome.
    expected_broken_orders: str | None = None


@dataclass(frozen=True)
class IntendedSkipGroupTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # How the feed member's gate skips itself: "hard", "soft", or "targets" off its targets.
    mode: str
    # The group's status once it ends.
    expected_group: str
    # Each member's status, by job.
    expected_members: dict[str, str]


@dataclass(frozen=True)
class SkipDecisionTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # SQL creating what the warehouse holds before the first run, such as the loaded tables.
    setup_sql: tuple[str, ...]
    # The member that selects the chain's view.
    view_member: str
    # The feeds that raise, a real failure that must still block what reads it.
    failing: tuple[str, ...]
    # The group's status once it ends.
    expected_group: str
    # Each member's status, by job.
    expected_members: dict[str, str]
    # The nodes that run and succeed, in the group as in one build.
    expected_ran: frozenset[str]
    # Unmanaged sources the chain reads besides the absent feed; one makes its loader a round trip,
    # which loads after the SQL.
    chain_reads: tuple[str, ...] = ()
    # How the absent feed skips itself, `soft` or `hard`.
    skip_mode: str = "soft"


@dataclass(frozen=True)
class BuiltBeforeTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # As for `SkipDecisionTestCase`; one build ran everything, the absent feed included, first.
    chain_reads: tuple[str, ...]
    # The group's status once it ends.
    expected_group: str
    # Each member's status, by job.
    expected_members: dict[str, str]


@dataclass(frozen=True)
class BlockedMemberTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    expected_group: str
    # The marts member's attempts in order, as (status, whether a person requested it).
    expected_marts_attempts: list[tuple[str, bool]]
    # The jobs whose runs raised a run failure alert, sorted.
    expected_alerts: list[str]
    # Orders, and whether totals was built.
    expected_warehouse: list[tuple[int, int]]
    # The report member's attempts in order, as for marts; empty without a report member.
    expected_report_attempts: list[tuple[str, bool]] = field(default_factory=list)
    # The sensors that requested a run, sorted.
    expected_sensors: list[str] = field(default_factory=list)
    # Their run keys in the same order; "{marts}" stands for the marts member's run ID.
    expected_run_keys: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class BlockedProducerLoadTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # The member that runs the loader: marts_job, with the asset, or a member of its own.
    loader_job: str
    # What each job that `blocked_group_files` doesn't define, or redefines, selects.
    selections: dict[str, str]
    # The members the loader's member waits for in the published group.
    expected_waits: list[str]
    # The checked attempt's nodes, as (key, status, the node it was skipped because of).
    expected_nodes: list[tuple[str, str, str | None]]


@dataclass(frozen=True)
class SiblingAssetLoadTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # The asset staging_job runs: one that fails, or one that only skips itself.
    asset_source: str
    expected_group: str
    expected_marts: str
    # The loader's source in marts_job, as (status, the node it was skipped because of).
    expected_load: tuple[str, str | None]
    expected_loader_called: bool
    # Files added to the project, such as an asset that relays the export for the loader to read.
    files: dict[str, str] = field(default_factory=dict)
    # The asset the loader reads, and what staging_job selects.
    loader_reads: str = "export_orders"
    staging_select: str = "stg_orders export_orders"
    # asset:relay_export in staging_job, as (status, the node it was skipped because of).
    expected_relay: list[tuple[str, str | None]] = field(default_factory=list)
    # The loader's skip events in Recall, as (the upstream it read, where its skip started).
    expected_recalled_load: list[tuple[object, object]] = field(default_factory=list)


@dataclass(frozen=True)
class SelfSkippingRetryTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # How the first attempt's status reason may start: it names the asset that failed first, never
    # its error, and both assets run at once, so either can fail first.
    expected_first_reasons: tuple[str, ...]
    # The retry's status, version and status reason.
    expected_retry: tuple[str, int, str]
    # The retry's nodes, as (key, status, the node it was skipped because of).
    expected_nodes: list[tuple[str, str, str | None]]


@dataclass(frozen=True)
class MemberRetryFunctionTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # What broken_orders selects as its amount on the version published while the group runs.
    republished_amount: str
    # The job group's file on that version, by path; empty to keep it.
    republished_group: dict[str, str]
    # The version the person's retry of staging_job runs on.
    expected_generation: int
    # The functions that retry freezes and builds.
    expected_functions: list[str]
    # The versions the group run records its members passed over, as (generation, reason code,
    # message).
    expected_skipped: list[tuple[int, str, str]]
    # The retry's nodes, as (key, status).
    expected_nodes: list[tuple[str, str]]
    # broken_orders' amounts once the group run ended.
    expected_amounts: list[tuple[int]]


@dataclass(frozen=True)
class HeldBackMemberTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # Files the group adds, and files written once the location published.
    files: dict[str, str]
    files_after_publication: dict[str, str]
    # The marts member's status and node counts.
    expected_marts: tuple[str, dict[str, int]]
    # The jobs whose runs raised a run failure alert, sorted.
    expected_alerts: list[str]
    # Text the marts member's status reason contains; empty when the test doesn't pin it.
    expected_marts_reason: str = ""


@dataclass(frozen=True)
class MemberCancelTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # What every member does when a job it depends on doesn't succeed.
    mode: Literal["partial", "skip", "run"]
    # Which member is cancelled: staging_job mid-statement, or marts_job while it waits for it.
    stage: Literal["running", "queued"]
    # How the cancel arrives: a person's member cancel, or an admin's cancel of the member's run.
    via: Literal["api", "cli"]
    # What the independent refunds member selects.
    refunds_sql: str
    # Each member as (job, status, its nodes as (key, status, the node it was skipped because of)).
    expected_members: list[tuple[str, str, list[tuple[str, str, str | None]]]]
    # The cancelled member's record: who cancelled it, by name when a person did, and their reason.
    expected_cancel: tuple[str | None, str | None]
    # Each skipped member's status reason, as (job, reason).
    expected_skip_reasons: list[tuple[str, str]]
    # The group run's status and a pattern its status reason matches.
    expected_group: tuple[str, str]
    # The jobs whose runs raised a run failure alert, sorted.
    expected_alerts: list[str]
    # A person's cancel of refunds_job once the group run ended, as (HTTP status, error).
    expected_refusal: tuple[int, str | None]


@dataclass(frozen=True)
class CancelRetryTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # What every member does when a job it depends on doesn't succeed.
    mode: Literal["partial", "skip", "run"]
    # Each attempt of marts_job, then of report_job, as (status, whether a person requested it).
    expected_marts: list[tuple[str, bool]]
    expected_report: list[tuple[str, bool]]
    # marts_job is cancelled while it waits for staging_job, whose refunds peer succeeds.
    stage: Literal["queued"] = "queued"
    refunds_sql: str = "SELECT 5 AS amount"


class CancelGroup(NamedTuple):
    """A scheduled group run whose staging member is running its statement."""

    worker: ScheduledWorker
    database: str
    url: str | None
    gate: Path
    group_id: str
    # The admin's password session, to cancel members as a person.
    session: tuple[str, str]


class BlockedGroup(NamedTuple):
    """A scheduled group run once its marts member ended, and the files that drive it."""

    worker: ScheduledWorker
    # The control store's URL, `sqlite://` for the server's own store.
    database: str
    # PostgreSQL's URL, else None.
    url: str | None
    # The CSV `broken_orders` reads, which holds no number until the test fixes it.
    feed: Path
    # The pipe `gate_orders` reads, which holds gate_job until the test opens it.
    gate: Path
    marts: dict[str, Any]
    group_id: str


@dataclass(frozen=True)
class WorkerRestartTestCase(WorkerExecutionTestCase):
    description: str
    shutdown_signal: int = 15
    expected_scheduler_exit: int = 0


@dataclass(frozen=True)
class BackfillExecutionTestCase(WorkerExecutionTestCase):
    description: str
    window_arguments: tuple[str, ...] = ()
    expected_window: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class GroupLaunch:
    """One request to run a group: its window, and what the request and the run count show."""

    description: str
    window: tuple[str, ...]
    expected_refused: bool
    # A fragment of the refusal; empty when the request applies.
    expected_stderr: str
    # The runs recorded once the request returns: the group and each of its members.
    expected_runs: int


@dataclass(frozen=True)
class GroupBackfillWindowTestCase:
    """Requests to run a group under one run ID, and the table its last member builds."""

    description: str
    group: str
    launches: list[GroupLaunch]
    table_query: str
    expected_rows: list[tuple[int]]
    # The windows a Python asset of the group noted, one `start|end` line per run of it.
    expected_windows: str = ""


@dataclass(frozen=True)
class WindowedBuildTestCase:
    """A local build with a cursor window of `select`: the cursorless group's nodes, a model
    without a cursor, and an asset declared only for another target."""

    description: str
    select: tuple[str, ...]
    expected_return_code: int
    expected_output: str
    # The windows the Python asset noted, one `start|end` line per run of it.
    expected_windows: str


@dataclass(frozen=True)
class CalendarRejectionTestCase:
    description: str
    expression: str
    expected_message: str
    horizon: str = "8s"
    timezone: str = "UTC"


@dataclass(frozen=True)
class CalendarRefreshTestCase:
    description: str
    expected_timezone: str
    backend: str


@dataclass(frozen=True)
class WarehouseHistoryTestCase:
    description: str
    adapter_name: str
    expected_page_lengths: tuple[int, ...]
    connection_key: str
    journal_modes: tuple[str, ...]
    append_fingerprints: Callable[..., None]


@dataclass(frozen=True)
class NewestVersionsTestCase:
    description: str
    adapter_name: str
    connection_key: str
    newest_versions: int | None
    expected_runs: dict[str, list[str]]


@dataclass(frozen=True)
class PageBytesTestCase:
    description: str
    adapter_name: str
    connection_key: str
    wide_rows: int
    definition_bytes: int
    expected_min_pages: int


@dataclass(frozen=True)
class CatalogConnectionTestCase:
    description: str
    adapter_name: str
    connection_key: str
    expected_run_id: str


@dataclass(frozen=True)
class StateEventsTestCase(CatalogConnectionTestCase):
    description: str
    expected_run_id: str
    fixture_name: str
    append_history: Callable[..., None]
    legacy_columns: tuple[str, ...] = ()


@dataclass(frozen=True)
class SyncPacingTestCase:
    """A tick-paced sync waits `added_rows / 100` ticks of 250 ms; git is asked every 2 s."""

    description: str
    adapter_name: str
    connection_key: str
    expected_run_id: str
    added_rows: int
    idle_seconds: float
    expected_max_seconds: float
    expected_max_git_calls: int


@dataclass(frozen=True)
class AutomaticHistoryTestCase:
    description: str
    adapter_name: str
    connection_key: str
    expected_run_id: str
    wide: bool = False
    initial_seconds: int = 8
    expected_average_bytes: int = 0


@dataclass(frozen=True)
class FingerprintHistoryTestCase:
    description: str
    adapter_name: str
    connection_key: str
    observed_at: datetime
    journal_modes: tuple[str, ...]
    fixture_paths: tuple[Path, ...]
    expected_legacy_runs: tuple[str, ...]


@dataclass(frozen=True)
class DevelopmentTestCase:
    description: str
    target: str
    arguments: tuple[str, ...]
    control_path: str
    expected_rows: list[tuple[int, int]]
    local_config: str = ""


@dataclass(frozen=True)
class DevelopmentExposureTestCase:
    description: str
    arguments: tuple[str, ...]
    expected_status: int
    expected_lines: tuple[str, ...]


@dataclass(frozen=True)
class DevelopmentAllowHostRefusalTestCase:
    description: str
    value: str
    expected_exit_code: int


@dataclass(frozen=True)
class DevelopmentDiscoveryTestCase:
    description: str
    expected_imports: int


@dataclass(frozen=True)
class DevelopmentWarningTestCase:
    description: str
    expected_line: str
    hidden_line: str


@dataclass(frozen=True)
class DevelopmentTerminalTestCase:
    description: str
    arguments: list[str]
    unset: frozenset[str]
    # How the client reads the code: `sys.stdin.readline()` or `getpass.getpass(...)` on /dev/tty.
    read_code: str
    expected_ready: str
    expected_sign_ins: list[str]
    # Whether the typed code is visible: a plain prompt echoes it, a getpass prompt never does.
    expected_code_shown: bool


@dataclass(frozen=True)
class DevelopmentStartupStopTestCase:
    description: str
    keys: bytes
    expected_exit_code: int
    expected_result: str


@dataclass(frozen=True)
class DevelopmentUnreadableRunTestCase:
    description: str
    # The stored request the earlier run is left with.
    stored_request: str
    # What the screen says once about that run.
    expected_warning: tuple[str, ...]
    expected_exit_code: int


@dataclass(frozen=True)
class DevelopmentHangUpTestCase:
    description: str
    expected_exit_code: int
    expected_status: str


@dataclass(frozen=True)
class ForcedWorkerStopTestCase:
    description: str
    first: signal.Signals
    second: signal.Signals
    expected_exit_code: int
    expected_worker_exit_code: int


@dataclass(frozen=True)
class WorkerHangUpTestCase:
    description: str
    expected_exit_code: int
    expected_status: str


@dataclass(frozen=True)
class DevelopmentActiveRunStopTestCase:
    description: str
    keys: bytes
    expected_exit_code: int
    expected_lines: list[str]
    expected_status: str


@dataclass(frozen=True)
class DevelopmentKeyStopTestCase:
    description: str
    keys: bytes
    expected_exit_code: int
    expected_result: str


@dataclass(frozen=True)
class DevelopmentSignalStopTestCase:
    description: str
    stop: signal.Signals
    expected_exit_code: int
    expected_result: str


@dataclass(frozen=True)
class DevelopmentStartFailureTestCase:
    description: str
    configuration: str
    expected_exit_code: int
    expected_lines: list[str]


@dataclass(frozen=True)
class DevelopmentEnvFileTestCase:
    description: str
    first_env_file: str
    second_env_file: str
    expected_card_row: str
    # The parts of the restart event line, in order of appearance.
    expected_restart: tuple[str, ...]
    # The `--project-dir` argument for the project, such as a symlink to it.
    project_argument: Callable[[Path], Path] = lambda project: project


@dataclass(frozen=True)
class PublishedSinkTestCase:
    description: str
    execution: WorkerExecutionTestCase
    # Each run node of the job's run on the worker as (key, status).
    expected_nodes: list[tuple[str, str]]


@dataclass(frozen=True)
class NamedJobsSinkTestCase:
    description: str
    # The ad-hoc build an admin launches once the scheduled run ends; its children are checked.
    adhoc: list[str]
    # Each child's (job, node, status), by job and node.
    expected_nodes: list[tuple[str, str, str]]


@dataclass(frozen=True)
class WorkerReportTestCase:
    description: str
    execution: WorkerExecutionTestCase
    # The ad-hoc command an admin launches once the scheduled run ends; that run is the one checked.
    adhoc: list[str]
    expected_status: str
    expected_nodes: list[tuple[str, str]]
    # A line of the run's human results, which its printed output must hold.
    expected_results: str
    # Recall event types the worker always records; the report never fed them.
    expected_recall_events: frozenset[str]


@dataclass(frozen=True)
class HeldNodeRunTestCase:
    description: str
    execution: WorkerExecutionTestCase
    # The ad-hoc command launched while another run holds `held_node`, one of the nodes it writes.
    adhoc: list[str]
    held_node: str
    # What the ad-hoc run wrote, read from the warehouse once it ends.
    warehouse_query: str
    expected_rows: list[tuple[Any, ...]]


@dataclass(frozen=True)
class DevelopmentMissingSecretsTestCase:
    description: str
    first_env_file: str
    second_env_file: str
    # The target's env file, relative to the project.
    env_file_name: str
    # What the printed warning says while the secrets are missing.
    expected_warning: tuple[str, ...]


@dataclass(frozen=True)
class ComposeDeploymentTestCase:
    description: str
    expected_warehouse_rows: list[list[int]]


@dataclass(frozen=True)
class InstalledRecoveryTestCase:
    description: str
    executable: str
    expected_rejection: str


@dataclass(frozen=True)
class CatalogWorkRelationTestCase:
    """A warehouse holding build work relations, lookalikes and a view that turns unreadable."""

    description: str
    adapter_name: str
    connection_key: str
    expected_skipped_warning: str


@dataclass(frozen=True)
class CatalogInspectionTestCase:
    description: str
    adapter_name: str
    connection_key: str
    expected_table_type: str
    expected_view_type: str
    expected_metadata_rows: int | None = None


@dataclass(frozen=True)
class CatalogOldNameViewTestCase:
    description: str
    # The DuckShop edge case: the models before and after their move, and SQL run afterwards.
    fixture: str
    # Each old-name view's mirrored still_ours once the location syncs.
    expected_still_ours: dict[str, bool]


@dataclass(frozen=True)
class CatalogBoundaryTestCase:
    description: str
    expected_page_delivered: bool


@dataclass(frozen=True)
class ReadFailureTestCase:
    description: str
    table: str
    expected_stderr: str
    expected_reply: dict[str, Any]


@dataclass(frozen=True)
class StatisticsRecoveryTestCase:
    description: str
    expected_log: str


@dataclass(frozen=True)
class StatisticsHorizonTestCase:
    description: str
    server_arguments: tuple[str, ...]
    expected_relations: tuple[str, ...]


@dataclass(frozen=True)
class AuditHorizonTestCase:
    description: str
    fixture: str
    expected_retained: int


@dataclass(frozen=True)
class RetentionRejectionTestCase:
    description: str
    arguments: tuple[str, ...]
    expected_error: str


@dataclass(frozen=True)
class StatisticsHorizonRejectionTestCase:
    description: str
    days: str
    expected_error: str


@dataclass(frozen=True)
class DenialMetadataTestCase:
    description: str
    expected_denial_count: int


@dataclass(frozen=True)
class CliLoginTestCase:
    description: str
    authentication: str
    expected_person_name: str


@dataclass(frozen=True)
class HttpLoginTestCase:
    description: str
    server_allows: bool
    login_flags: tuple[str, ...]
    expected_fragment: str


@dataclass(frozen=True)
class HttpConsentTestCase:
    description: str
    expected_anonymous_refusal: str
    expected_consent_refusal: str
    expected_warning: str
    expected_signed_in_answers: tuple[str, str]


@dataclass(frozen=True)
class CliCleanupTestCase:
    description: str
    server: str
    expected_exit: int


@dataclass(frozen=True)
class SchedulerCrashTestCase:
    description: str
    fixture: str
    expected_anomalies: dict[str, int]
    expected_minimum_kills: int


@dataclass(frozen=True)
class SharedAuditPublicationTestCase:
    description: str
    create_project: Callable[[Path], None]
    target: str
    expected_audits: frozenset[str]
    expected_count: int


@dataclass(frozen=True)
class ProjectRolesTestCase:
    description: str
    roles_file: str
    expected_warning: str
    expected_denial: str


@dataclass(frozen=True)
class ProjectRoleRunTestCase:
    description: str
    role: str
    expected_response: tuple[int, Any]


@dataclass(frozen=True)
class ProjectRoleReadTestCase:
    description: str
    role: str
    expected_runs: list[Any]


@dataclass(frozen=True, kw_only=True)
class ChangedJobTestCase(WorkerExecutionTestCase):
    description: str
    project_toml: str
    warehouse_file: str
    consumption_table: str
    raw_tables_sql: tuple[str, ...]
    new_order_sql: str
    execute: Callable[[Path, str], list[tuple[Any, ...]]]
    expected_runs: tuple[tuple[str, frozenset[str], dict[str, int], frozenset[str]], ...]


@dataclass(frozen=True)
class AdhocVerbTestCase:
    """An ad-hoc verb a worker runs after its prerequisites, and the run's node and check rows."""

    description: str
    prerequisites: list[list[str]]
    command: list[str]
    expected_selection: list[str]
    expected_run_nodes: list[tuple[str, str, str]]
    # Files the worker's checkout gains after it verified the final run, which must not run.
    rewrites: dict[str, str] = field(default_factory=dict)
    expected_status: str = "success"
    # Files that replace the published project's own before publication.
    files: dict[str, str] = field(default_factory=dict)
    # A warehouse query after the final run, and its rows.
    warehouse_query: str = "SELECT 1"
    expected_warehouse_rows: list[tuple[Any, ...]] = field(default_factory=lambda: [(1,)])
    # Each load node's rows, as its run node and its finish event report them.
    expected_load_rows: list[tuple[str, int | None]] = field(default_factory=list)


@dataclass(frozen=True)
class AdhocRunTestCase:
    """An ad-hoc command a person checks and launches through `sqb server`, and what follows."""

    description: str
    person: Literal["admin", "developer"]
    command: list[str]
    expected_permissions: list[list[Any]]
    expected_status: str
    expected_reason: str
    expected_statements: bool
    expected_customers_tables: int
    job_settings: str = ""
    expected_scheduled_status: str = "success"
    expected_worker_log: str = ""


@dataclass(frozen=True)
class AdhocLoadVarsTestCase:
    """An ad-hoc load or run with variables, who may launch it, and what the worker did."""

    description: str
    person: Literal["admin", "developer"]
    command: list[str]
    expected_permissions: list[list[Any]]
    # The HTTP status a refused launch returns; None when it launches and succeeds.
    expected_refusal: int | None
    expected_inventory_tables: int
    day_query: str = "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'daily_customers'"
    expected_day_rows: list[tuple[int]] = field(default_factory=lambda: [(0,)])
    # One entry per recorded compile: whether its hash differs from the published one.
    expected_compiled: list[bool] = field(default_factory=list)
    expected_status: str = "success"
    # The error the worker reports when the run fails.
    expected_reason: str = ""


@dataclass(frozen=True)
class AdhocInheritedWindowTestCase:
    """A person's windowed build whose model without a cursor failed, and their rebuild of it."""

    description: str
    window: list[str]
    # Options that keep the rebuild from fitting an exact rerun, so it runs as a person's build.
    rebuild_options: list[str]
    expected_flag: int


@dataclass(frozen=True)
class ChangedPlanPreviewTestCase:
    description: str
    edited_model: str
    edit: tuple[str, str]
    expected_changed: dict[str, Any]


@dataclass(frozen=True)
class PlanPreviewTestCase:
    description: str
    edited_files: dict[str, str]
    injected_sql: tuple[str, ...]
    expected_window_models: tuple[str, ...]
    expected_unplanned_cursor_models: tuple[str, ...]
    expected_added_unknowns: tuple[str, ...]


@dataclass(frozen=True)
class SinkPlanPreviewTestCase:
    description: str
    # The node keys the location plans, as the server freezes them.
    selection: list[str]
    # Each planned sink as (name, action).
    expected_sinks: list[tuple[str, str]]


@dataclass(frozen=True)
class UnsyncedHistoryPlanTestCase:
    description: str
    # The plans' settings in order; the last asks for the changed-build count.
    settings: tuple[dict[str, object], ...]
    expected_changed_runs: tuple[str, ...]


@dataclass(frozen=True)
class HeldPlanTestCase:
    description: str
    settings: tuple[dict[str, object], ...]
    fresh: frozenset[int]
    expected_runs: tuple[tuple[str, ...], ...]
    expected_compiles: int
    expected_held_plans: int
    expected_held_test_plannings: int
    expected_reused: tuple[bool, ...]


@dataclass(frozen=True)
class RulesAtLoadTestCase:
    description: str
    model_sql: str
    expected_health: dict[str, Any] = field(default_factory=dict)
    expected_terminal: str = ""
    expected_rule_evaluations: int = 0


@dataclass(frozen=True)
class UnknownSourceAccessTestCase:
    description: str
    added_files: dict[str, str]
    selection: list[str]
    expected_unknown: str


@dataclass(frozen=True)
class RecordedMovePreviewTestCase:
    description: str
    header: str
    moved_builds: int
    dropped_types: tuple[str, ...]
    expected_decision: str
    expected_completed: bool
    expected_code: str
    expected_old_name_action: str | None


@dataclass(frozen=True)
class SyncedFreshnessTestCase:
    description: str
    files: dict[str, str]
    expected_absent: str
    expected_line: str


@dataclass(frozen=True)
class FailedPlanTestCase:
    description: str
    files: dict[str, str]
    edited_file: str
    edit: tuple[str, str]
    selection: list[str]
    expected_error_model: str
    expected_code: str
    expected_reason: str


@dataclass(frozen=True)
class ChangedBuildPublicationTestCase:
    description: str
    edit: tuple[str, str]
    expected_published: dict[str, list[str]]


@dataclass(frozen=True)
class ChangedBuildEveryReasonTestCase:
    description: str
    excluded: str
    edited_model: str
    edit: tuple[str, str]
    expected_published: dict[str, list[str]]


@dataclass(frozen=True)
class PythonFanOutPlanTestCase:
    description: str
    assets: int
    rows: int
    expected_printed_bytes: tuple[int, int]
    expected_changed_modules: list[str]
    expected_identity_diff_stats: dict[str, dict[str, object]]


@dataclass(frozen=True)
class NoDynamicAdapterSyncTestCase:
    description: str
    fixture: str
    expected_open_holds: tuple[str, ...]


@dataclass(frozen=True)
class ChangedBuildReplanTestCase:
    description: str
    edit: tuple[str, str]
    expected_published: dict[str, list[str]]
    expected_rebuilt: dict[str, list[str]]


@dataclass(frozen=True)
class ProviderSecretsHealthTestCase:
    description: str
    # Providers the target's allow_missing_secrets lists.
    allowed: tuple[str, ...]
    expected_missing: int
    expected_allowed: bool
    # What the location prints about them, and what it must not print.
    expected_output_fragments: tuple[str, ...]
    unexpected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class DevelopmentSecretReloadTestCase:
    description: str
    # The project's .env before and after the secret is added.
    first_env_file: str
    second_env_file: str
    expected_first_status: str
    # (node key, status, error code) of the node that uses the provider in the first run.
    expected_first_node: tuple[str, str, str | None]
    expected_second_status: str


@dataclass(frozen=True)
class LocationCantRunTestCase:
    description: str
    # The plan request's settings, such as variables that make the location compile again.
    settings: dict[str, object]
    expected_cant_run: list[dict[str, object]]


@dataclass(frozen=True)
class DevelopmentInvalidEnvFileTestCase:
    description: str
    # The project's .env at start, and the edit the parser rejects.
    first_env_file: str
    invalid_env_file: str
    expected_status: str
    expected_reason: str
    # A value in the invalid line, which no output may show.
    secret_text: str


@dataclass(frozen=True)
class SensorTrialCase:
    """One `sqb sensor try`: the function's answer, the event choice and what the command says."""

    description: str
    mode: str
    # `{event}` and `{run}` stand for the watched run's event ID and run ID.
    choice: tuple[str, ...]
    expected_exit: int
    expected_stdout: str


@dataclass(frozen=True)
class SensorFunctionsTestCase:
    description: str
    worker: WorkerExecutionTestCase
    expected_failure_code: str
    expected_failure: str
    expected_started_job: str
    expected_trials: tuple[SensorTrialCase, ...]
    # Provider secret values the location's environment sets; no stored tick or trial output
    # may show them.
    expected_masked: dict[str, str]
    # Provider secret values only a `.env` file sets, masked the same way.
    dotenv_secrets: dict[str, str]


class SensorHarness(NamedTuple):
    """A sensor test's files, sign-in and CLI environment."""

    root: Path
    origin: str
    certificate: Path
    modes: Path
    calls: Path
    binary: str
    environment: dict[str, str]


@dataclass(frozen=True)
class CheckSensorsTestCase:
    description: str
    worker: WorkerExecutionTestCase
    # Each failed or warned check the check sensor is called with, as (check, status).
    expected_check_events: list[tuple[str, str]]
    # The run event's failed checks and failed nodes.
    expected_failed_checks: list[str]
    expected_failed_nodes: list[str]


@dataclass(frozen=True)
class PythonFailureTestCase(WorkerExecutionTestCase):
    description: str
    expected_error_start: str = ""
    expected_error_end: str = ""
    expected_error_below: int = 0


@dataclass(frozen=True)
class SecretAdviceTestCase:
    description: str
    command: tuple[str, ...]
    # The target's env file, relative to the project.
    env_file_name: str
    expected_help: str
    expected_flag_suggested: bool
    expected_failure: bool = True


@dataclass(frozen=True)
class DevelopmentRepublishTestCase:
    description: str
    release: str
    expected_exit_code: int
    expected_items: int


@dataclass(frozen=True)
class SessionRepublishTestCase:
    description: str
    reason: str
    expected_exit_code: int
    expected_state: str


@dataclass(frozen=True)
class NodeStatusTestCase:
    description: str
    first_depends_on: str
    job_select: str
    job_settings: str
    files: dict[str, str]
    expected_statuses_during_second: dict[str, str]
    expected_rerun_selection: frozenset[str]


@dataclass(frozen=True)
class HungCheckTestCase:
    description: str
    check_every: str
    check_starts_within_seconds: float
    expected_message: str


@dataclass(frozen=True)
class EmptyDiscoveryTestCase:
    description: str
    first_items: tuple[str, ...]
    expected_nodes: frozenset[str]
    expected_kept_items: tuple[str, ...]


@dataclass(frozen=True)
class ParallelItemsTestCase:
    description: str
    first_depends_on: str
    job_select: str
    expected_status: str
    expected_statuses: dict[str, str]


@dataclass(frozen=True)
class ItemLogsTestCase:
    description: str
    depends_on: str
    job_select: str
    job_settings: str
    max_parallel: int
    outcomes: dict[str, str]
    files: dict[str, str]
    expected_statuses: dict[str, str]


@dataclass(frozen=True)
class RunningItemsTestCase:
    description: str
    depends_on: str
    job_select: str
    job_settings: str
    max_parallel: int
    files: dict[str, str]
    expected_running: int
    expected_pending: int


@dataclass(frozen=True)
class WaitingCheckTestCase:
    description: str
    check_seconds: int
    expected_finished: bool
    expected_restarts: int


@dataclass(frozen=True)
class CancelledChainTestCase:
    description: str
    max_parallel: int
    expected_first_run: list[str]
    expected_second_run: list[str]
    expected_statuses: dict[str, str]
    expected_torn_down: bool


@dataclass(frozen=True)
class InterruptedStepsTestCase:
    description: str
    expected_status: str
    expected_statuses: dict[str, str]
    expected_notice: str


@dataclass(frozen=True)
class WaitingRepublishTestCase:
    description: str
    check_seconds: int
    release: str
    expected_exit_code: int
    expected_check_finished: bool


@dataclass(frozen=True)
class CheckoutPublishTestCase:
    description: str
    target: str
    expected_generation: int
    # The scheduled job's `schedule` line, or empty when the project's calendar goes unused.
    schedule: str
    renews_calendar: bool
    backend: str


@dataclass(frozen=True)
class PublishRoleTestCase:
    """A project role granting `snapshot.publish` on development only, on one control store."""

    description: str
    backend: str
    expected_refusal: str
    expected_key_refusal: str


@dataclass(frozen=True)
class FolderCalendarRenewalTestCase:
    description: str
    target: str
    generation: int
    # The calendar result the location records for the folder-published snapshot.
    expected_outcome: str


@dataclass(frozen=True)
class RecoveryUploadTestCase:
    description: str
    target: str
    # The generation the next upload gets once the location serves the held one.
    expected_generation: int


@dataclass(frozen=True)
class KeyedRepublishTestCase:
    description: str
    role: str
    sign_in_arguments: tuple[str, ...]
    expected_exit_code: int
    expected_stderr: str
    expected_generation: int
    expected_release: str


@dataclass(frozen=True)
class AnonymousRepublishTestCase:
    description: str
    # The server.toml `[server] allow_anonymous_republish` value.
    allowed: bool
    expected_exit_code: int
    expected_stderr: str
    expected_generation: int
    # The status of the discovered-sets read without credentials.
    expected_readback_status: int


@dataclass(frozen=True)
class CancelledWriteTestCase:
    description: str
    job_select: str
    job_settings: str
    files: dict[str, str]
    expected_statuses: dict[str, str]
    expected_rerun: list[str]
    # How long after the cancel lands a finished step's result write still runs; 0 adds no wait.
    result_write_seconds: float = 0


@dataclass(frozen=True)
class UnknownDependencyTestCase:
    description: str
    first: str
    then: str
    removed: tuple[str, ...]
    missing: str
    expected_nodes: frozenset[str]


@dataclass(frozen=True)
class UnknownDependencyDiscoverTestCase:
    description: str
    dependency: str
    expected_error: str


@dataclass(frozen=True)
class UnknownTagTestCase:
    description: str
    backend: str
    first: str
    edits: dict[str, str]
    expected_nodes: frozenset[str]
    expected_error: str


@dataclass(frozen=True)
class ServerOutageTestCase:
    """A server whose control database can't be reached: its URL and what health says."""

    description: str
    database_url: str
    expected_reason: str
    expected_case: str


@dataclass(frozen=True)
class ServerPoolSizeTestCase:
    """A server's set control database pool size and how its start-up ends."""

    description: str
    database_connections: int
    expected_exit_code: int
    expected_message: str


@dataclass(frozen=True)
class RuntimeSinkTestCase:
    """A location interpreter's sinks and what it says each delivered."""

    description: str
    sink_source: str
    # Each sink's name, and whether it failed every event it accepted.
    expected_sinks: tuple[tuple[str, bool], ...]


@dataclass(frozen=True)
class LiveLogTestCase:
    """An asset that logs or prints its first step, then waits for the test to release it."""

    description: str
    first_step: str
    expected_live_logs: list[tuple[str, str]]
    expected_live_output: list[str]
    expected_logs: list[tuple[str, str]]


@dataclass(frozen=True)
class LogOverflowTestCase:
    """An asset that logs more `ctx.log` lines than a node keeps."""

    description: str
    lines: int
    expected_kept: int
    expected_last_log: tuple[str, str]


@dataclass(frozen=True)
class PinnedVersionFilesTestCase:
    description: str
    # Whether version 1's file copy is still there when the marts job starts.
    keep_copy: bool
    expected_marts_status: str
    # Text the marts run's status reason holds; empty matches any.
    expected_reason: str
    # What the warehouse holds once the group ends.
    warehouse_query: str
    expected_rows: list[tuple[int, ...]]
    # The local database file, created before version 1 publishes; a name without the
    # `.duckdb` suffix is walked as content.
    database_file: str = "warehouse.duckdb"


@dataclass(frozen=True)
class ControlOutageTestCase:
    description: str
    backend: Literal["sqlite", "postgres"]
    # How many items the held asset builds; each finishes while the control server is down.
    items: int
    expected_status: str
    # How long the control server stays down once every item has finished.
    held_seconds: float = 0
    # The run process's SQLBUILD_RUN_PROCESS_CONTROL_GRACE; empty for its default.
    grace: str = ""
    # A line the server's log must show, such as why the worker stopped.
    expected_log: str = ""


@dataclass(frozen=True)
class LostWorkerTestCase:
    description: str
    # The DuckShop edge case that holds the expected node statuses, codes and message.
    fixture: str
    # The Python node module that holds until its process is killed, and where it is written.
    node_module: str
    node_source: str
    # Other project files, such as the managed source a loader fills.
    files: dict[str, str]
    # The orders model's query.
    model_sql: str
    # What the scheduled job selects, and the node the kill leaves failed.
    job_select: str
    failed_node: str
    expected_status: str


@dataclass(frozen=True)
class ManagedLoaderCatalogTestCase:
    description: str
    # Each catalog node's kind and dependencies, by node key.
    expected_nodes: dict[str, tuple[str, list[str]]]
    # Each selector's selected keys and refusal code, as the server's selection API answers.
    expected_selections: dict[str, tuple[list[str], str | None]]


@dataclass(frozen=True)
class OwnTablesAuditServerTestCase:
    """A served target with models outside any target schema, and where its audit history goes."""

    description: str
    target_schema: str
    expected_state_schema: str


@dataclass(frozen=True)
class PreservedOwnTablesServerTestCase:
    """A warehouse a `preserve` target builds in, and the adapter its cost-recording one extends."""

    description: str
    base_adapter: str
    warehouse_connection: Callable[[], AbstractContextManager[str]]
    expected_state_schema: str
    # More model files, such as a model in the own-tables schema of another database.
    extra_models: dict[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class CloneJanitorJobTestCase:
    description: str
    # The project, scheduled job and warehouse the worker runs.
    worker: WorkerExecutionTestCase
    # Each run node's status and action, by node key.
    expected_nodes: dict[str, tuple[str, str | None]]


@dataclass(frozen=True)
class CloneJanitorPlanTestCase:
    description: str
    # The project, scheduled build job and warehouse the location serves.
    worker: WorkerExecutionTestCase
    # The clone or janitor command a person plans, and runs after it.
    command: list[str]
    # Each node the plan names, with what it would do; `worker.warehouse_query` counts 0 before
    # the run and 1 after it.
    expected_plan: dict[str, str]


@dataclass(frozen=True)
class CopyPreviewTestCase:
    description: str
    # The project whose job builds before the plan, and the clone or janitor command planned.
    worker: WorkerExecutionTestCase
    command: list[str]
    # Each node the plan names, with what it would do.
    expected_plan: dict[str, str]
    # Whether the person asks to check the plan against the live warehouse.
    live: bool
    # What the test holds on the warehouse file while the plan runs: its write lock, so any
    # connection fails, or nothing.
    holding: Callable[[Path], AbstractContextManager[object]]
    # The plan's account of the synced copy it planned from; `None` for a plan that read live.
    expected_unknowns: list[str] | None
    # Whether planning opened a warehouse connection.
    expected_connected: bool


@dataclass(frozen=True)
class AdhocCloneTestCase:
    description: str
    # The project and scheduled clone job whose run the ad-hoc clone names.
    worker: WorkerExecutionTestCase
    expected_selection: list[str]
    # Each permission the clone check needs, as [action, allowed].
    expected_permissions: list[list[str | bool]]
    expected_clone_note: str
    # Each node of the ad-hoc clone run: its status and action.
    expected_nodes: dict[str, tuple[str, str | None]]
    # The run selector the clone names the scheduled run with: `run`, `failed` or `skipped`.
    selector: str = "run"
    expected_run_status: str = "success"


@dataclass(frozen=True)
class AdhocJanitorBoundTestCase:
    description: str
    # A target holding a table the project no longer builds, and the project's `[janitor]`.
    worker: WorkerExecutionTestCase
    command: list[str]
    # The check's and the launch's refusal, or None when the janitor runs.
    expected_error: str | None
    # How many archived copies of the stale table the target holds afterwards.
    expected_archived: int


@dataclass(frozen=True)
class CronScheduleTestCase:
    description: str
    # Each test owning a cron schedule as "<file>::<function or constant>", and each fixture with
    # one as its path below the DuckShop orchestration edge cases.
    expected_scheduled: frozenset[str]


@dataclass(frozen=True)
class RuntimePlanCollectorTestCase:
    description: str
    # A line the project's Python asset module runs once it has recorded the collector's state,
    # such as a raise that fails the plan's compile.
    asset_tail: str
    # Whether the runtime replies with a plan rather than a failure.
    expected_plan: bool


@dataclass(frozen=True)
class RuntimePlanStepsTestCase:
    description: str
    # The command line the location plans after `--project-dir`, and the command it previews.
    command: list[str]
    previews: str
    # Each step the runtime reports, in order, before it replies with the plan.
    expected_steps: list[str]


@dataclass(frozen=True)
class FunctionRerunTestCase:
    description: str
    # The job's exclude line, or "" for a job that excludes nothing.
    exclude: str
    # Each run's frozen selection: the first run's, then its rerun from failure's.
    expected_selections: tuple[list[str], list[str]]
    # The functions each run creates, which are the functions its write set holds.
    expected_functions: list[str]


@dataclass(frozen=True)
class ForceCancelTestCase:
    description: str
    # How the person's forced cancel is answered, as (HTTP status, body or error).
    expected_force_response: tuple[int, Any]
    # The run's status and reason once its worker stops, or the claims it still holds when refused.
    expected_end: list[tuple[Any, ...]]
    # The grace the run listing says the server gave its worker, and whether it then killed it.
    expected_stop: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class LostRunTakeoverTestCase:
    description: str
    # The case of the `lost_run_takeover` DuckShop edge case that holds the node outcomes.
    case: str
    # What the warehouse answers when the next run looks for the lost run's statements.
    answer: str
    # Whether the next run's status reason names the lost run.
    expected_reason_names_lost_run: bool
    # The job the next run runs: the lost run's own, or one selecting only the model, which
    # loads its source without selecting it.
    next_job: str = "annual_orders_job"


@dataclass(frozen=True)
class RunEdgesTestCase:
    description: str
    worker: WorkerExecutionTestCase
    # `sqb dag` keys a run holds under another name: an intermediate loader as the source it writes,
    # and a node's items by each item. A check is a row of the node it checks, with no edges.
    dag_keys: dict[str, str]
    # The run's lineage as (upstream, downstream) node keys.
    expected_edges: list[tuple[str, str]]


@dataclass(frozen=True)
class RuntimePlanStopTestCase:
    description: str
    # The command line the location plans after `--project-dir`, and the command it previews.
    command: list[str]
    previews: str
    # The steps the runtime reports before it replies, and the message of the failure it replies.
    expected_steps: list[dict[str, object]]
    expected_message: str


@dataclass(frozen=True)
class RuntimeGroupStopTestCase:
    description: str
    # The jobs of the group's members, each planning a build of the whole project.
    jobs: list[str]
    # The members the runtime reports starting, and its reply.
    expected_progress: list[dict[str, object]]
    expected_reply: dict[str, object]


@dataclass(frozen=True)
class RuntimeRefusedPlanTestCase:
    description: str
    # The request's key: "plan" for one plan, "group_plan" for a group of `jobs`.
    kind: str
    jobs: list[str]
    # The reply's members, absent for one plan, and the message of the failure it replies.
    expected_reply: tuple[object, str]


@dataclass(frozen=True)
class RuntimeGroupFreshnessTestCase:
    description: str
    # The jobs of the group's members, each planning a build of the whole project.
    jobs: list[str]
    # The runtime's log lines about source freshness for the whole group.
    expected_lines: list[str]


@dataclass(frozen=True)
class RuntimeGroupCompileTestCase:
    description: str
    # The jobs of the group's members, each planning a build of the whole project.
    jobs: list[str]
    # Each member the runtime reports starting and each step it names, none of them compiling.
    expected_progress: list[dict[str, object]]


@dataclass(frozen=True)
class SqlTestListingTestCase:
    description: str
    # A project directory copied whole and compiled for `target`.
    project: Path
    target: str
    # SQL tests missing from the listing, whether every listed one reads at least one node, and the
    # nodes they read that the listing lacks.
    expected_unlisted_reads_and_unknown: tuple[set[str], bool, set[str]]


@dataclass(frozen=True)
class AdhocAuditGateRerunTestCase:
    """A build whose gating audit fails, the reruns that select it, and what each records."""

    description: str
    # Rerun commands; `{build}` stands for the failed build's run id.
    reruns: tuple[tuple[str, ...], ...]
    expected_build: tuple[str, list[tuple[str, str, str]], int]
    expected_reruns: list[tuple[str, list[tuple[str, str, str]], int]]


@dataclass(frozen=True)
class PlanWakeTestCase:
    description: str
    # The command each plan previews, and how many plans follow the first once the location is idle.
    command: list[str]
    plans: int
    # The longest any of those plans may take from asking to its result, in seconds: well under the
    # two seconds a plan slot waits between polls.
    expected_max_seconds: float


@dataclass(frozen=True)
class SlowServerStartTestCase:
    """A server that announces its control API only after `ready_after_seconds`."""

    description: str
    ready_after_seconds: float
    address: str
    expected_api_url: str


@dataclass(frozen=True)
class HeldWarehouseTestCase:
    """A warehouse file another process holds for `held_seconds` after it is written."""

    description: str
    held_seconds: float
    expected_rows: list[tuple[Any, ...]]


@dataclass(frozen=True)
class LatePidTestCase:
    """A worker that creates its PID file before it writes its PID into it."""

    description: str
    pid_after_seconds: float
    expected_reads_worker_pid: bool


@dataclass(frozen=True)
class SemanticPublicationTestCase:
    """A project with semantics published from a location, the target it publishes, and the file
    `sqb compile --manifest` writes that its snapshot's semantic document must equal."""

    description: str
    fixture: str
    target: str
    expected_document_file: str


@dataclass(frozen=True)
class RoundTripGroupTestCase:
    """A job group whose first member runs the SQL and the Python that exports and publishes a
    file, and whose second member loads that file and builds what reads it."""

    description: str
    # The round-trip fixture's exporter the build runs.
    export: str
    expected_group: str
    expected_members: dict[str, str]
    expected_load: str
    # What the warehouse holds after the group: the summary, or whether it exists at all.
    warehouse_query: str
    expected_rows: list[tuple[Any, ...]]


@dataclass(frozen=True)
class SemanticExportGroupTestCase:
    """A job group whose first member builds the semantic shop's models and whose second builds
    the tables SQLMetric exports from its metric views."""

    description: str
    # The body of the orders model under its unchanged MODEL header.
    orders_sql: str
    expected_group: str
    expected_members: dict[str, str]
    # The nodes the exports member ran, with their status.
    expected_export_nodes: list[tuple[Any, ...]]
    # Two queries on the warehouse once the group has ended, which must return the same rows.
    warehouse_query: str
    expected_query: str


@dataclass(frozen=True)
class PlanCopyCleanupTestCase:
    """Copy files a location's target already has when the location starts, each named by what
    follows the target's prefix, with `{dead}` for a process that has exited and `{live}` for one
    still running."""

    description: str
    expected_removed: tuple[str, ...]
    expected_kept: tuple[str, ...]


@dataclass(frozen=True)
class RuntimeJanitorCopyTestCase:
    description: str
    # When the copy last synced every state table, or None before it has.
    synced_at: str | None
    # The plan's `synced_copy.unknown_until_run`.
    expected_unknowns: list[str]
