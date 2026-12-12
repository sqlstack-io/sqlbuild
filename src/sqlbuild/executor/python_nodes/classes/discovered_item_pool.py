"""Runs ready Python nodes on threads within their limits; only the calling thread records them."""

from __future__ import annotations

import sys
from collections import Counter
from collections.abc import Callable, Mapping
from concurrent.futures import FIRST_COMPLETED, Future, ThreadPoolExecutor, wait
from contextvars import copy_context
from dataclasses import replace
from threading import Lock
from time import monotonic
from typing import Any

from sqlbuild._native import BuildVerdicts, CommandTerminated, termination_requested
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.compiler.python_nodes.types import PythonNodeStatus
from sqlbuild.executor.node_results.main._direct_store import build_direct_node_result_store
from sqlbuild.executor.python_nodes.constants import (
    ABANDONABLE_THREAD_PREFIX,
    ABANDONED_STEPS_NOTICE,
    CANCEL_GRACE_SECONDS,
    CANCEL_REPEAT_SECONDS,
    STEP_SETTLE_SECONDS,
)
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.executor.python_nodes.main._raise_if_stopped import raise_if_stopped
from sqlbuild.executor.python_nodes.main._ready import run_ready_python_node
from sqlbuild.executor.python_nodes.main._wait_for_ended import wait_for_ended
from sqlbuild.executor.python_nodes.models import (
    DiscoveredItemCallbacks,
    ItemSlot,
    PythonNodeExecutionResult,
    PythonNodeRunState,
    PythonNodeRuntime,
    RunningItem,
)
from sqlbuild.executor.python_nodes.types import ExecutablePythonNode
from sqlbuild.runtime.execution_limits._helpers.running import running_steps
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope
from sqlbuild.runtime.execution_limits.main.cancel_running_statements import (
    cancel_running_statements,
)


class DiscoveredItemPool:
    """One connection and result store per running node, each within its limit in `limits`."""

    def __init__(
        self,
        *,
        limits: Mapping[str, tuple[str, int]],
        runtime: PythonNodeRuntime,
        run_state: PythonNodeRunState,
        verdicts: BuildVerdicts,
        callbacks: DiscoveredItemCallbacks,
    ) -> None:
        self._limits: Mapping[str, tuple[str, int]] = limits
        self._runtime: PythonNodeRuntime = runtime
        self._verdicts: BuildVerdicts = verdicts
        self._run_state: PythonNodeRunState = run_state
        self._callbacks: DiscoveredItemCallbacks = callbacks
        self._write_lock: Lock = Lock()
        self._idle: list[ItemSlot] = []
        self._opened: list[ItemSlot] = []
        self._running: dict[Future[PythonNodeExecutionResult], RunningItem] = {}
        self._cancelled: bool = False
        self._waited_seconds: float = CANCEL_GRACE_SECONDS

    def run(self) -> None:
        """Run until no node is ready or running; only a cancel leaves a thread unjoined."""

        threads: ThreadPoolExecutor = ThreadPoolExecutor(
            max_workers=sum(dict(self._limits.values()).values()),
            thread_name_prefix=ABANDONABLE_THREAD_PREFIX,
        )
        try:
            try:
                self._run_until_drained(threads)
            except KeyboardInterrupt:
                self._cancel()
                raise
            except BaseException:
                self._finish_running()
                raise
        finally:
            self._release(threads)

    def _run_until_drained(self, threads: ThreadPoolExecutor) -> None:
        while True:
            self._submit_ready(threads)
            if not self._running:
                return
            done: set[Future[PythonNodeExecutionResult]] = wait_for_ended(self._running)
            for future in [future for future in self._running if future in done]:
                self._settle(future=future, result=future.result())

    def _submit_ready(self, threads: ThreadPoolExecutor) -> None:
        started: set[str] = {item.node.name for item in self._running.values()}
        running_by_set: Counter[str] = Counter(item.set_name for item in self._running.values())
        node: ExecutablePythonNode
        for node in self._callbacks.ready():
            raise_if_stopped()
            if node.name in started:
                continue
            limited: tuple[str, int] | None = self._limits.get(node.name)
            if limited is None or running_by_set[limited[0]] >= limited[1]:
                continue
            upstream: tuple[PythonNodeExecutionResult, ...] = self._callbacks.upstream_results(
                node.name
            )
            slot: ItemSlot = self._take_slot()
            future: Future[PythonNodeExecutionResult] = Future()
            self._running[future] = RunningItem(node=node, set_name=limited[0], slot=slot)
            started.add(node.name)
            running_by_set[limited[0]] += 1
            self._report_start(node=node)
            _ = threads.submit(
                copy_context().run,
                self._run_into,
                future=future,
                run=self._callbacks.run or run_ready_python_node,
                node=node,
                upstream_results=upstream,
                verdicts=self._verdicts,
                runtime=replace(
                    self._runtime, connection=slot.connection, result_store=slot.result_store
                ),
                statement_recorder=StatementRecorder(),
                run_state=self._run_state,
            )

    @staticmethod
    def _run_into(
        *,
        future: Future[PythonNodeExecutionResult],
        run: Callable[..., PythonNodeExecutionResult],
        **arguments: Any,
    ) -> None:
        """Run one item into `future`, tracked before it was submitted, unless it was cancelled."""

        if not future.set_running_or_notify_cancel():
            return
        try:
            future.set_result(run(**arguments))
        except BaseException as error:
            future.set_exception(error)

    def _unstarted(self) -> list[RunningItem]:
        """Take out each item no thread has begun; its cancelled future keeps one from beginning."""

        return [self._running.pop(future) for future in list(self._running) if future.cancel()]

    def _report_start(self, *, node: ExecutablePythonNode) -> None:
        """Report that `node` has its slot, unless the build's verdicts keep it from running."""

        if self._callbacks.started is None:
            return
        if (
            self._verdicts.off_target(node.name) is None
            and self._verdicts.skip_node(node.name) is None
        ):
            self._callbacks.started(node.name)

    def _settle(
        self,
        *,
        future: Future[PythonNodeExecutionResult],
        result: PythonNodeExecutionResult,
    ) -> None:
        """Record and report `result` while no item writes its own."""

        item: RunningItem = self._running[future]
        with self._write_lock:
            self._callbacks.complete(node=item.node, result=result)
        del self._running[future]
        self._idle.append(item.slot)

    def _finish_running(self) -> None:
        """After an error: start nothing more, and settle what is running as it returns."""

        try:
            _ = self._unstarted()
            while self._running:
                done: set[Future[PythonNodeExecutionResult]] = wait_for_ended(self._running)
                for future in [future for future in self._running if future in done]:
                    if future.exception() is None:
                        self._settle(future=future, result=future.result())
                    else:
                        del self._running[future]
        except KeyboardInterrupt:
            self._cancel()
            raise

    def _cancel(self) -> None:
        """Keep successes and report the rest cancelled, even if a cancel or wake comes again."""

        self._cancelled = True
        cancel_running_statements()
        started: float = monotonic()
        deadline: float = self._stopping_deadline()
        self._waited_seconds = deadline - started
        while True:
            try:
                self._report_until(deadline)
                return
            except CommandTerminated:
                continue
            except KeyboardInterrupt:
                if not termination_requested():
                    raise

    def _stopping_deadline(self) -> float:
        """The default wait, or until each running step's cancel callbacks had their grace.

        Steps running callbacks are reported stopping, so the server waits for them too.
        """

        now: float = monotonic()
        scopes: list[CancelScope] = [
            scope
            for item in self._running.values()
            if (scope := running_steps.running(item.node.name)) is not None and scope.ran_callbacks
        ]
        ends: list[float] = [end for scope in scopes if (end := scope.deadline()) is not None]
        if not ends:
            return now + CANCEL_GRACE_SECONDS
        latest: float = max(ends)
        if self._runtime.on_stopping is not None:
            self._runtime.on_stopping(
                tuple(sorted(scope.node for scope in scopes)), max(0.0, latest - now)
            )
        return max(now + CANCEL_GRACE_SECONDS, latest + STEP_SETTLE_SECONDS)

    def _report_until(self, deadline: float) -> None:
        """Report each item as it ends, those already done at `deadline` too, then the rest."""

        for item in self._unstarted():
            self._report_cancelled(item)
        while self._running:
            cancel_running_statements()
            done: set[Future[PythonNodeExecutionResult]]
            done, _ = wait(
                self._running,
                timeout=max(0.0, min(CANCEL_REPEAT_SECONDS, deadline - monotonic())),
                return_when=FIRST_COMPLETED,
            )
            if not done and monotonic() >= deadline:
                break
            for future in [future for future in self._running if future in done]:
                self._report_ended(future)
        if not self._running:
            return
        steps: str = ", ".join(sorted(item.node.name for item in self._running.values()))
        _ = sys.stderr.write(
            ABANDONED_STEPS_NOTICE.format(steps=steps, seconds=round(self._waited_seconds))
        )
        for item in self._running.values():
            self._report_cancelled(item)

    def _report_ended(self, future: Future[PythonNodeExecutionResult]) -> None:
        """Report an ended item, its identity write neither blocking steps nor able to stop this."""

        item: RunningItem = self._running[future]
        error: BaseException | None = future.exception()
        if error is not None or future.result().status != PythonNodeStatus.SUCCESS:
            self._report_cancelled(
                item,
                external_work=error.external_work if isinstance(error, StepCancelled) else None,
            )
        elif item.node.name not in self._run_state.results_by_name:
            try:
                self._callbacks.complete(node=item.node, result=future.result())
            except (Exception, KeyboardInterrupt):
                if item.node.name not in self._run_state.results_by_name:
                    raise
        _ = self._running.pop(future, None)

    def _report_cancelled(self, item: RunningItem, *, external_work: str | None = None) -> None:
        """Report `item` cancelled; with `external_work`, why work it started may still run."""

        if self._callbacks.cancelled is None:
            return
        if external_work is None:
            self._callbacks.cancelled(item.node.name)
        else:
            self._callbacks.cancelled(item.node.name, external_work)

    def _take_slot(self) -> ItemSlot:
        if self._idle:
            return self._idle.pop()
        runtime: PythonNodeRuntime = self._runtime
        connection: Any = runtime.adapter.connect(dict(runtime.connection_config))
        result_store: Any | None = runtime.result_store
        if result_store is None and runtime.persist_node_results:
            result_store = build_direct_node_result_store(
                adapter=runtime.adapter,
                connection=connection,
                database=runtime.default_database,
                schema=runtime.default_schema,
                target_config=runtime.target_config,
                read_also=(runtime.resolved_loader_location,),
                write_lock=self._write_lock,
            )
        slot: ItemSlot = ItemSlot(connection=connection, result_store=result_store)
        self._opened.append(slot)
        return slot

    def _release(self, threads: ThreadPoolExecutor) -> None:
        """Join and close; leave a cancelled step still running its slot and its providers."""

        abandoned: bool = self._cancelled and bool(self._running)
        if abandoned and self._runtime.providers is not None:
            self._runtime.providers.leave_open()
        threads.shutdown(wait=not abandoned)
        held: list[ItemSlot] = [item.slot for item in self._running.values()] if abandoned else []
        slot: ItemSlot
        for slot in self._opened:
            if all(slot is not kept for kept in held):
                self._runtime.adapter.close(slot.connection)
        self._opened.clear()
        self._idle.clear()
