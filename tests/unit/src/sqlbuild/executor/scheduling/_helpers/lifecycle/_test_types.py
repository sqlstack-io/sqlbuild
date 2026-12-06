from dataclasses import dataclass

from sqlbuild.executor.scheduling.types import LifecycleNodeStatus


@dataclass(frozen=True)
class LifecycleSchedulerTestCase:
    description: str
    expected_order: tuple[str, ...]
    expected_statuses: tuple[LifecycleNodeStatus, ...]
    expected_skip_reasons: tuple[str | None, ...]


@dataclass(frozen=True)
class LifecycleSchedulerErrorTestCase:
    description: str
    expected_error_fragment: str
