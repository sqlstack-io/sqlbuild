"""Python read-side SQL-read Python lifecycle execution helpers."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import replace
from typing import Any

from sqlbuild._native import (
    BuildVerdicts,
    CostContext,
    DiscoveredPythonNode,
    PythonNodeGraph,
    output_node_scope,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.compiler.python_nodes.types import PythonNodeKind, PythonNodeStatus, SkipMode
from sqlbuild.executor.node_results.main._direct_store import build_direct_node_result_store
from sqlbuild.executor.python_nodes._helpers.discovered_items import pool_limits
from sqlbuild.executor.python_nodes._helpers.fingerprinting import (
    try_write_python_node_identity_fingerprint,
)
from sqlbuild.executor.python_nodes._helpers.ingress_execution import _to_executable_python_node
from sqlbuild.executor.python_nodes.classes.discovered_item_pool import DiscoveredItemPool
from sqlbuild.executor.python_nodes.constants import PLAIN_NODES_LIMIT_KEY
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.executor.python_nodes.main._ready import run_ready_python_node
from sqlbuild.executor.python_nodes.models import (
    DiscoveredItemCallbacks,
    PythonNodeExecutionResult,
    PythonNodeRunState,
    PythonNodeRuntime,
)
from sqlbuild.executor.python_nodes.types import ExecutablePythonNode, PythonIdentityRecorder
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


class ReadSidePythonExecutionTracker:
    """Dispatch selected read-only Python nodes once the verdicts end the SQL nodes they wait on."""

    def __init__(
        self,
        *,
        python_graph: PythonNodeGraph,
        selected_python_names: frozenset[str],
        runtime: PythonNodeRuntime,
        verdicts: BuildVerdicts,
        identity_recorder: PythonIdentityRecorder | None = None,
        on_node_complete: Callable[[object], None] | None = None,
        on_asset_start: Callable[[str], None] | None = None,
        on_node_cancelled: Callable[..., None] | None = None,
    ) -> None:
        self._python_graph: PythonNodeGraph = python_graph
        self._selected_python_names: frozenset[str] = selected_python_names
        self._runtime: PythonNodeRuntime = runtime
        self._verdicts: BuildVerdicts = verdicts
        self._identity_recorder: PythonIdentityRecorder | None = identity_recorder
        self._on_node_complete: Callable[[object], None] | None = on_node_complete
        self._on_asset_start: Callable[[str], None] | None = on_asset_start
        self._on_node_cancelled: Callable[..., None] | None = on_node_cancelled
        self._parallel: dict[str, tuple[str, int]] = pool_limits(
            nodes=(python_graph.nodes_by_name[name] for name in selected_python_names),
            runtime=runtime,
        )
        self._result_store: Any | None = (
            runtime.result_store
            if runtime.result_store is not None
            else (
                build_direct_node_result_store(
                    adapter=runtime.adapter,
                    connection=runtime.connection,
                    database=runtime.default_database,
                    schema=runtime.default_schema,
                    target_config=runtime.target_config,
                    read_also=(runtime.resolved_loader_location,),
                )
                if runtime.persist_node_results
                else None
            )
        )
        self._completed_python_names: set[str] = set()
        self._results_by_name: dict[str, PythonNodeExecutionResult] = {}
        self._run_state: PythonNodeRunState = PythonNodeRunState()

    @property
    def results(self) -> tuple[PythonNodeExecutionResult, ...]:
        return tuple(self._results_by_name.values())

    def finalize_unrun_python_nodes(self) -> tuple[PythonNodeExecutionResult, ...]:
        """Record selected Python nodes that could not run after SQL scheduling finished."""

        finalized_results: list[PythonNodeExecutionResult] = []
        node_name: str
        for node_name in sorted(self._selected_python_names):
            if node_name in self._completed_python_names:
                continue
            node: DiscoveredPythonNode = self._python_graph.nodes_by_name[node_name]
            with ResourceAttemptLifecycle(
                resource_id=f"{node.kind.value}:{node.name}",
                resource_kind=node.kind.value,
                resource_name=node.name,
                run_id=self._runtime.run_id,
            ) as lifecycle:
                reason, mode, root = self._verdicts.not_run(node.name)
                result: PythonNodeExecutionResult = PythonNodeExecutionResult(
                    node_name=node.name,
                    kind=node.kind,
                    status=PythonNodeStatus.SKIPPED,
                    skip_mode=SkipMode(mode),
                    skip_reason=reason,
                    skipped_because_of=root,
                )
                self._results_by_name[node.name] = result
                self._completed_python_names.add(node.name)
                finalized_results.append(result)
                lifecycle.skipped(
                    skip_code="dependency" if mode == SkipMode.HARD else "fan_in", skip_mode=mode
                )
        return tuple(finalized_results)

    def dispatch_ready_python_nodes(self) -> None:
        """Run every ready node, those the pool may run side by side at once, reporting each."""

        progressed: bool = True
        while progressed:
            progressed = False
            node_name: str
            for node_name in sorted(self._selected_python_names):
                if not self._is_ready(node_name):
                    continue
                if self._pooled(node_name):
                    self._run_parallel_items()
                else:
                    self._execute_python_node(self._python_graph.nodes_by_name[node_name])
                progressed = True

    def _is_ready(self, node_name: str) -> bool:
        if node_name in self._completed_python_names:
            return False
        node: DiscoveredPythonNode = self._python_graph.nodes_by_name[node_name]
        return (
            node.kind == PythonNodeKind.ASSET
            and not self._verdicts.waits(node_name)
            and self._python_dependencies_satisfied(node)
        )

    def _pooled(self, node_name: str) -> bool:
        """Whether `node_name` runs in the pool; a plain asset only beside another ready node."""

        limited: tuple[str, int] | None = self._parallel.get(node_name)
        if limited is None:
            return False
        return limited[0] != PLAIN_NODES_LIMIT_KEY or len(self._ready_items()) > 1

    def _run_parallel_items(self) -> None:
        DiscoveredItemPool(
            limits=self._parallel,
            runtime=self._runtime,
            run_state=self._run_state,
            verdicts=self._verdicts,
            callbacks=DiscoveredItemCallbacks(
                ready=self._ready_items,
                upstream_results=self._upstream_results,
                complete=self._complete_item,
                started=self._on_asset_start,
                cancelled=self._on_node_cancelled,
            ),
        ).run()

    def _ready_items(self) -> tuple[ExecutablePythonNode, ...]:
        return tuple(
            _to_executable_python_node(self._python_graph.nodes_by_name[name])
            for name in sorted(self._parallel)
            if self._is_ready(name)
        )

    def _complete_item(
        self, *, node: ExecutablePythonNode, result: PythonNodeExecutionResult
    ) -> None:
        if self._on_node_complete is not None:
            self._on_node_complete(result)
        self._finalize_owned_result(node=node, result=result)

    def _upstream_results(self, node_name: str) -> tuple[PythonNodeExecutionResult, ...]:
        return tuple(
            self._results_by_name[upstream_name]
            for upstream_name in self._python_graph.upstream_deps.get(node_name, ())
            if upstream_name in self._results_by_name
        )

    def _python_dependencies_satisfied(self, node: DiscoveredPythonNode) -> bool:
        upstream_name: str
        for upstream_name in self._python_graph.upstream_deps.get(node.name, ()):
            if upstream_name in self._selected_python_names:
                if upstream_name not in self._completed_python_names:
                    return False
        return True

    def _execute_python_node(self, node: DiscoveredPythonNode) -> None:
        runtime: PythonNodeRuntime = replace(
            self._runtime, result_store=self._result_store, on_start=self._on_asset_start
        )
        try:
            result: PythonNodeExecutionResult = run_ready_python_node(
                node=_to_executable_python_node(node),
                upstream_results=self._upstream_results(node.name),
                verdicts=self._verdicts,
                runtime=runtime,
                statement_recorder=StatementRecorder(),
                run_state=self._run_state,
                on_result=self._finalize_owned_result,
            )
        except StepCancelled as cancelled:
            if self._on_node_cancelled is not None and cancelled.external_work is not None:
                self._on_node_cancelled(node.name, cancelled.external_work)
            raise
        if self._on_node_complete is not None:
            self._on_node_complete(result)

    def _finalize_owned_result(
        self, *, node: ExecutablePythonNode, result: PythonNodeExecutionResult
    ) -> None:
        discovered_node: DiscoveredPythonNode = self._python_graph.nodes_by_name[node.name]
        self._run_state.record_result(result=result)
        self._results_by_name[discovered_node.name] = result
        self._completed_python_names.add(discovered_node.name)
        if result.status != PythonNodeStatus.SUCCESS:
            return
        with (
            output_node_scope(f"{discovered_node.kind.value}:{discovered_node.name}"),
            CostContext.resource_scope(
                resource_type=discovered_node.kind.value,
                resource_name=discovered_node.name,
                phase="finalize",
            ),
        ):
            if self._identity_recorder is not None:
                self._identity_recorder(identity=discovered_node.identity, _target_name=None)
            else:
                try_write_python_node_identity_fingerprint(
                    identity=discovered_node.identity,
                    adapter=self._runtime.adapter,
                    connection=self._runtime.connection,
                    run_id=self._runtime.run_id,
                    database=self._runtime.default_database,
                    schema=self._runtime.default_schema,
                )
