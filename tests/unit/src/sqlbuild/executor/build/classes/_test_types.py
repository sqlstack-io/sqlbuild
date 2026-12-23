"""Test types for build scheduler class tests."""

from collections.abc import Callable
from dataclasses import dataclass

from sqlbuild._native import CompiledResourceType, NodeOutcome
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scheduling.types import ExecutionStatus


@dataclass(frozen=True)
class MicrobatchBoundedFutureTestCase:
    """Expected future bounds for one large microbatch phase."""

    description: str
    batch_count: int
    global_concurrency: int
    model_concurrency: int
    expected_max_subworker_futures: int


@dataclass(frozen=True)
class SqlTestAuthoredOrderTestCase:
    description: str
    case_names: tuple[str, ...]
    expected_order: tuple[str, ...]


@dataclass(frozen=True)
class SchedulerDiagnosticsTestCase:
    description: str
    expected_state_count: int
    expected_running: int
    expected_ready: int
    expected_waiting: int
    expected_limit: int
    expected_aborted: int = 0


@dataclass(frozen=True)
class SchedulerIdentityTestCase:
    description: str
    expected_invocation_id: str
    expected_run_id: str


@dataclass(frozen=True)
class JobLimitedBuildTestCase:
    """A small build graph run through the concurrent dispatch loop with per-job limits."""

    description: str
    # Each node and the nodes it waits for.
    upstream: dict[str, tuple[str, ...]]
    node_jobs: dict[str, tuple[str, ...]]
    job_limits: dict[str, int]
    max_concurrency: int
    failing: frozenset[str]
    # The most nodes of each named job, or of the whole build under "*", seen running at once.
    expected_peaks: dict[str, int]
    expected_skipped: tuple[str, ...]


@dataclass(frozen=True)
class SubworkerReservationTestCase:
    """Running and queued microbatch coordinators, and the sub-worker slots one of them gets."""

    description: str
    job_limits: dict[str, int]
    # Nodes of each job already running, the coordinator's included.
    job_running: dict[str, int]
    coordinator_jobs: tuple[str, ...]
    queued_coordinator_jobs: tuple[tuple[str, ...], ...]
    max_concurrency: int
    expected_demand: int
    expected_reservations: tuple[bool, ...]


@dataclass(frozen=True)
class SubworkerWarehouseTestCase:
    """A microbatch sub-worker taking a pooled connection a previous node may have moved."""

    description: str
    coordinator_warehouse: str | None
    earlier_warehouse: str | None
    expected_statements: tuple[str, ...]


@dataclass(frozen=True)
class NodeWarehouseFailureTestCase:
    description: str
    node_warehouse: str | None
    expected_message: str
    resource_type: CompiledResourceType = CompiledResourceType.MODEL
    expected_result_type: type = ModelExecutionResult


@dataclass(frozen=True)
class ClaimReleaseBuildTestCase:
    """A worker build in which `failing` fails while `slow`, unblocked by it, still runs."""

    description: str
    # Each node and the nodes it reads.
    upstream: dict[str, tuple[str, ...]]
    failing: str
    slow: str
    # Nodes an end-of-build audit reads, and models whose relation already exists.
    end_audit_reads: frozenset[str]
    existing_models: frozenset[str]
    # Each node whose write claim the build gives up, and whether `slow` was still running then.
    expected_released: dict[str, bool]
    # Loads Python ingress ran, and ones it skipped, before the build starts.
    ingress_loaded: frozenset[str] = frozenset()
    ingress_skipped: frozenset[str] = frozenset()
    # Nodes the build leaves out, which pass reads on between the nodes it runs.
    left_out: frozenset[str] = frozenset()


@dataclass(frozen=True)
class HeldReaderClaimsTestCase:
    """A worker build in which `failing`, left out, fails while `reader`, now held back, runs."""

    description: str
    # Each node and the nodes it reads; the build runs `selected` and leaves out the rest.
    upstream: dict[str, tuple[str, ...]]
    selected: frozenset[str]
    reader: str
    failing: str
    # The claims given up while `reader` runs, and every claim given up once it ends.
    expected_while_running: tuple[str, ...]
    expected_after: tuple[str, ...]


@dataclass(frozen=True)
class UnreportedNodeTestCase:
    description: str
    error: BaseException
    # Each node result the build recorded, as (node name, status, error message, rows affected).
    expected_recorded: list[tuple[str, ExecutionStatus, str | None, int | None]]
    # What escapes the build; the injected error's own type when None.
    expected_escaped: type[BaseException] | None = None
    recording_error: Exception | None = None
    resource_type: CompiledResourceType = CompiledResourceType.MODEL


@dataclass(frozen=True)
class FailedNodeKindTestCase:
    description: str
    resource_type: CompiledResourceType
    expected_type: type[object]


@dataclass(frozen=True)
class MidFlightRecordingFailureTestCase:
    description: str
    expected_message: str
    # Each result the build recorded, as (node name, status).
    expected_recorded: list[tuple[str, ExecutionStatus]]


@dataclass(frozen=True)
class SubworkerFailureTestCase:
    """A microbatch sub-worker's batch that returns its failure, or none."""

    description: str
    batch_failure: object | None
    # Whether the connection is marked to be checked before its next use.
    expected_checked: bool


@dataclass(frozen=True)
class FailFastStartTestCase:
    description: str
    upstream_outcome: NodeOutcome
    expected_failure_stopped: bool


@dataclass(frozen=True)
class LeftOutLayerScaleTestCase:
    """A 10K-model graph whose selected readers wait on selected ancestors behind left-out nodes."""

    description: str
    # Each model's upstream names, and the models the build selects.
    graph: Callable[[], tuple[dict[str, tuple[str, ...]], frozenset[str]]]
    expected_ready_at_start: int
    expected_dispatched: int
    # Scheduling's dependency reads, lookups and the dependencies they return, per node and edge.
    expected_max_reads_per_node_and_edge: int


@dataclass(frozen=True)
class EndedBeforeBuildTestCase:
    """A build whose left-out middle model or selected ancestor ended before it started."""

    description: str
    ended: frozenset[str]
    expected_ready_at_start: int
    expected_order: tuple[str, ...]
