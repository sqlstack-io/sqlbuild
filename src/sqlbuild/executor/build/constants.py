"""Build executor constants."""

from __future__ import annotations

from sqlbuild._native import PlanAction
from sqlbuild.executor.run.types import ExecutionPhase

INCREMENTAL_ACTIONS: frozenset[PlanAction] = frozenset(
    {
        PlanAction.INCREMENTAL_APPEND,
        PlanAction.INCREMENTAL_DELETE_INSERT,
        PlanAction.INCREMENTAL_MERGE,
    }
)
DYNAMIC_ACTIONS: frozenset[PlanAction] = frozenset(
    {
        PlanAction.CREATE_DYNAMIC,
        PlanAction.ALTER_DYNAMIC,
        PlanAction.KEEP_DYNAMIC,
    }
)

BUILD_WORKER_FAILED_CODE: str = "N001"
BUILD_UNKNOWN_RESOURCE_FAILED_CODE: str = "N002"
BUILD_MODEL_ENTRY_MISSING_CODE: str = "N003"
BUILD_CUSTOM_MATERIALIZATION_MISSING_CODE: str = "N004"
BUILD_SOURCE_FRESHNESS_BLOCKED_CODE: str = "N005"
BUILD_FIRST_BUILD_OVER_EXISTING_CODE: str = "N006"
BUILD_UPSTREAM_NEVER_BUILT_CODE: str = "N007"
BUILD_CLONE_KIND_MISMATCH_CODE: str = "N008"
BUILD_FINGERPRINTS_UNRECORDED_CODE: str = "N009"
BUILD_FUNCTION_EXCLUDED_CODE: str = "N010"
BUILD_RESULT_UNRECORDED_CODE: str = "N012"
BUILD_RETENTION_UNRECONCILED_CODE: str = "N013"
BUILD_SINK_MODEL_FAILED_CODE: str = "N014"
SINK_NOT_DELIVERED: str = "delivery not available yet"
CLAIM_POLL_SECONDS: float = 2.0
SCHEDULER_FAILURE_REASON: str = "the build scheduler failed while {step}"
APPEND_RETRY_PHASES: frozenset[ExecutionPhase] = frozenset(
    {
        ExecutionPhase.PRE_HOOK,
        ExecutionPhase.STAGING,
        ExecutionPhase.TYPE_ENFORCEMENT,
        ExecutionPhase.CONTRACT,
        ExecutionPhase.AUDIT,
    }
)
RETRY_WAIT_SLICE_SECONDS: float = 0.25
