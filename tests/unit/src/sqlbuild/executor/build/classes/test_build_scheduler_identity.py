"""Identity propagation tests for primary concurrent scheduler submissions."""

from __future__ import annotations

from collections import deque
from typing import Any

import pytest
from dagnet.engine.models import NodeCompletion

from sqlbuild._native import CompiledObjectKey, CompiledResourceType
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.observability import (
    ExecutionIdentity,
    current_execution_identity,
    invocation_scope,
    run_scope,
)
from tests.unit.src.sqlbuild.executor.build.classes._test_types import SchedulerIdentityTestCase
from tests.unit.src.sqlbuild.executor.build.classes.helpers import bare_scheduler, verdicts_for


@pytest.mark.parametrize(
    "test_case",
    [
        SchedulerIdentityTestCase(
            description="regular primary worker",
            expected_invocation_id="inv-regular",
            expected_run_id="run-regular",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_regular_primary_work_when_scheduler_submits_then_identity_is_propagated(
    test_case: SchedulerIdentityTestCase,
) -> None:
    key: CompiledObjectKey = CompiledObjectKey(CompiledResourceType.SOURCE, "orders")
    observed: list[ExecutionIdentity | None] = []
    scheduler: Any = bare_scheduler()
    scheduler._engine.ready = deque((key,))
    scheduler._verdicts = verdicts_for({})
    scheduler._engine.max_concurrency = 1
    scheduler._engine.coordinating = lambda _key: False
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.mark_complete = lambda _key: None
    scheduler._engine.report_state = lambda: None
    scheduler.complete = lambda **_kwargs: None

    def worker(worker_key: CompiledObjectKey) -> None:
        observed.append(current_execution_identity())
        scheduler._engine.completion_queue.put(
            NodeCompletion(
                key=worker_key,
                result=ModelExecutionResult(
                    model_name=worker_key.name,
                    status=ExecutionStatus.SUCCESS,
                ),
            )
        )

    scheduler._engine.worker = worker

    with invocation_scope(test_case.expected_invocation_id):
        with run_scope(test_case.expected_run_id):
            scheduler._engine.run_concurrent()

    assert observed[0] is not None
    assert observed[0].invocation_id == test_case.expected_invocation_id
    assert observed[0].run_id == test_case.expected_run_id


@pytest.mark.parametrize(
    "test_case",
    [
        SchedulerIdentityTestCase(
            description="microbatch primary worker",
            expected_invocation_id="inv-microbatch",
            expected_run_id="run-microbatch",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_microbatch_primary_work_when_scheduler_submits_then_identity_is_propagated(
    test_case: SchedulerIdentityTestCase,
) -> None:
    key: CompiledObjectKey = CompiledObjectKey(CompiledResourceType.MODEL, "orders")
    observed: list[ExecutionIdentity | None] = []
    scheduler: Any = bare_scheduler()
    scheduler._engine.ready = deque((key,))
    scheduler._verdicts = verdicts_for({})
    scheduler._engine.max_concurrency = 2
    scheduler._engine.coordinating = lambda _key: True
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.mark_complete = lambda _key: None
    scheduler._engine.report_state = lambda: None
    scheduler.complete = lambda **_kwargs: None

    def worker(key: CompiledObjectKey) -> None:
        observed.append(current_execution_identity())
        scheduler._engine.completion_queue.put(
            NodeCompletion(
                key=key,
                result=ModelExecutionResult(
                    model_name=key.name,
                    status=ExecutionStatus.SUCCESS,
                ),
            )
        )

    scheduler._engine._coordinator_worker = worker

    with invocation_scope(test_case.expected_invocation_id):
        with run_scope(test_case.expected_run_id):
            scheduler._engine.run_concurrent()

    assert observed[0] is not None
    assert observed[0].invocation_id == test_case.expected_invocation_id
    assert observed[0].run_id == test_case.expected_run_id
