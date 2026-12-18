from dataclasses import dataclass
from datetime import datetime

from sqlbuild._native import (
    CursorBounds,
    FutureCursorsConfig,
    SelectionStalenessGraph,
    SelectionStalenessWarning,
)


@dataclass(frozen=True)
class CloneBoundaryTestCase:
    description: str
    upstream: dict[str, tuple[str, ...]]
    selected: frozenset[str]
    clonable_nodes: frozenset[str]
    view_nodes: frozenset[str]
    expected_boundary_nodes: frozenset[str]
    expected_view_chain_nodes: frozenset[str]


@dataclass(frozen=True)
class DirectSourceFreshnessPlanOutputTestCase:
    description: str
    expected_has_source_freshness: bool


@dataclass(frozen=True)
class HookFunctionPlanOutputTestCase:
    description: str
    expected_hook_names: tuple[str, ...]


@dataclass(frozen=True)
class StaticCommandPlanningTestCase:
    description: str
    expected_names: tuple[str, ...] = ()
    expected_reason: str | None = None


@dataclass(frozen=True)
class MaximumStartCapTestCase:
    description: str
    target_max: str
    target_eligible_max: str | None
    upstream_min: str
    upstream_max: str
    cursor_type: str
    cursor_grain: str | None
    lookback: str | None
    start_override: str | None
    incremental_strategy: str
    expected_start: str
    expected_has_safety: bool


@dataclass(frozen=True)
class MaximumStartWarnAfterTestCase:
    """A capped automatic start, and whether its `warn_after` keeps it a note."""

    description: str
    target_max: str
    warn_after: str | None
    expected_warns: bool


@dataclass(frozen=True)
class MaximumStartGrainTestCase:
    """A planner cursor snapshot, as read, against the automatic-start horizon at its grain."""

    description: str
    target_max: str
    target_eligible_max: str | None
    upstream: tuple[str, str]
    cursor_grain: str
    lookback: str | None
    invocation_time: datetime
    expected_start: str
    expected_capped: bool


@dataclass(frozen=True)
class MaximumStartErrorTestCase:
    description: str
    action: str
    incremental_strategy: str
    incremental_mode: str | None
    expected_error_fragment: str


@dataclass(frozen=True)
class MaximumStartUnsafeFallbackTestCase:
    description: str
    target_eligible_max: str | None
    upstream_min: str
    cursor_start: str | None
    expected_error_fragment: str


@dataclass(frozen=True)
class MaximumStartFutureEndInteractionTestCase:
    description: str
    upstream_max: str
    expected_end: str
    expected_future_end_safety: bool


@dataclass(frozen=True)
class ExternalBlockedPlanOutputTestCase:
    description: str
    expected_model_names: tuple[str, ...]


@dataclass(frozen=True)
class SelectorExpansionTestCase:
    description: str
    raw: str
    expected_core: str
    expected_upstream: bool
    expected_downstream: bool


@dataclass(frozen=True)
class SelectorExpansionErrorTestCase:
    description: str
    raw: str
    expected_error_type: type[Exception]


@dataclass(frozen=True)
class SelectionStalenessClassifierTestCase:
    description: str
    graph: SelectionStalenessGraph
    expected_warnings: tuple[SelectionStalenessWarning, ...]


@dataclass(frozen=True)
class InclusiveCursorEndTestCase:
    description: str
    end: str
    cursor_type: str | None
    cursor_grain: str | None
    expected_end: str


@dataclass(frozen=True)
class AdvanceCursorEndTestCase:
    description: str
    value: str
    cursor_type: str | None
    cursor_grain: str | None
    expected_end: str


@dataclass(frozen=True)
class CursorEndRoundTripTestCase:
    description: str
    inclusive_value: str
    cursor_type: str | None
    cursor_grain: str | None
    expected_round_trip: str


@dataclass(frozen=True)
class CursorBoundDisplayTestCase:
    description: str
    value: str
    cursor_type: str | None
    cursor_grain: str | None
    expected_display: str


@dataclass(frozen=True)
class EffectiveMicrobatchBatchSizeTestCase:
    description: str
    batch_size: str
    effective_grain: str
    expected_batch_size: str


@dataclass(frozen=True)
class FutureCursorSafetyTestCase:
    description: str
    bounds: CursorBounds
    config: FutureCursorsConfig
    invocation_time: datetime
    cursor_grain: str
    has_complete_override: bool
    expected_start: str
    expected_end: str
    expected_has_safety: bool
    expected_error_fragment: str | None = None


@dataclass(frozen=True)
class ProtectedRebuildBlockedTestCase:
    description: str
    external_blocked_model_names: tuple[str, ...]
    expected_action: str


@dataclass(frozen=True)
class DeepChainStalenessTestCase:
    description: str
    depth: int
    expected_trigger_count: int
