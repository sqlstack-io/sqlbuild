"""A build's end-of-build audits: those that gate models run as nodes, the rest after the build."""

from __future__ import annotations

from collections.abc import Callable
from itertools import chain
from typing import Any

from sqlbuild._native import (
    AuditPlanEntry,
    CompiledObjectKey,
    CompiledResourceType,
    NodeOutcome,
    PlanOutput,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._failed_audit_result import stopped_audit_result
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.build._helpers.end_audits import run_end_audits, skipped_end_audit
from sqlbuild.executor.build.types import NodeDeps


class EndAudits:
    """Each gating audit as a node between its reads and the models it gates, and every result."""

    def __init__(
        self,
        *,
        plan: PlanOutput | None = None,
        adapter: BaseAdapter | None = None,
        run_id: str = "",
        audits: tuple[AuditPlanEntry, ...] = (),
    ) -> None:
        self._plan: PlanOutput | None = plan
        self._adapter: BaseAdapter | None = adapter
        self._run_id: str = run_id
        self.gates: dict[CompiledObjectKey, AuditPlanEntry] = {}
        self._upstream: dict[CompiledObjectKey, list[CompiledObjectKey]] = {}
        self._downstream: dict[CompiledObjectKey, list[CompiledObjectKey]] = {}
        self._results: list[AuditExecutionResult] = []
        self._at_end: tuple[AuditPlanEntry, ...] = audits
        if plan is None:
            return
        audit: AuditPlanEntry
        for audit in audits:
            gated: tuple[CompiledObjectKey, ...] = plan.audit_gates.get(audit.name, ())
            if not gated or audit.ignore_failure:
                continue
            key: CompiledObjectKey = CompiledObjectKey(CompiledResourceType.AUDIT, audit.name)
            self.gates[key] = audit
            for node in audit.scope_deps:
                self._upstream.setdefault(key, []).append(node)
                self._downstream.setdefault(node, []).append(key)
            for node in gated:
                self._downstream.setdefault(key, []).append(node)
                self._upstream.setdefault(node, []).append(key)
        self._at_end = tuple(audit for audit in audits if audit not in self.gates.values())

    def reads(self) -> tuple[CompiledObjectKey, ...]:
        """What the gating audits read, in the build or left out of it."""

        return tuple(chain.from_iterable(self._upstream.get(key, ()) for key in self.gates))

    def before(self, *, key: CompiledObjectKey, deps: NodeDeps) -> tuple[CompiledObjectKey, ...]:
        """What `key` waits for: its upstream nodes in `deps`, and the audits that gate it."""

        return (*deps.get(key, ()), *self._upstream.get(key, ()))

    def after(self, *, key: CompiledObjectKey, deps: NodeDeps) -> tuple[CompiledObjectKey, ...]:
        """What waits for `key`: its downstream nodes in `deps`, and the models an audit gates."""

        return (*deps.get(key, ()), *self._downstream.get(key, ()))

    def run(
        self, *, key: CompiledObjectKey, connection: Any, warehouse_failure: str | None
    ) -> AuditExecutionResult:
        """Run the gating audit `key` on `connection`, failing it when the warehouse switch did."""

        if warehouse_failure is not None:
            return stopped_audit_result(
                audit=self.gates[key], error=RuntimeError(warehouse_failure)
            )
        plan, adapter = self._planned()
        return run_end_audits(
            end_audits=(self.gates[key],),
            adapter=adapter,
            connection=connection,
            model_locations=plan.model_locations,
            seed_locations=plan.seed_locations,
            source_map=plan.source_map,
            run_id=self._run_id,
        )[0]

    def failed(self, *, key: CompiledObjectKey, error: Exception) -> AuditExecutionResult | None:
        """The failed result of the gating audit `key` when `error` stopped it; none for a node."""

        audit: AuditPlanEntry | None = self.gates.get(key)
        if audit is None:
            return None
        return stopped_audit_result(audit=audit, error=error)

    def record(self, result: AuditExecutionResult) -> NodeOutcome:
        """Keep a gating audit's result; one that blocks holds back the models it gates."""

        self._results.append(result)
        return NodeOutcome.FAILED if result.blocks else NodeOutcome.SUCCEEDED

    def skipped(self, *, key: CompiledObjectKey, reason: str) -> NodeOutcome:
        """Keep the gating audit `key` as skipped for `reason`, since it never ran."""

        self._results.append(
            skipped_end_audit(
                audit=self.gates[key], not_run=False, skip_reason=reason, run_id=self._run_id
            )
        )
        return NodeOutcome.NOT_RUN

    def finish(
        self, *, connection: Callable[[], Any], unbuilt: set[CompiledObjectKey]
    ) -> tuple[AuditExecutionResult, ...]:
        """Run the audits left for the end whose reads exist, skip the rest; every result."""

        if self._plan is None:
            return tuple(self._results)
        plan: PlanOutput = self._plan
        runnable: list[AuditPlanEntry] = []
        skipped: list[AuditExecutionResult] = []
        audit: AuditPlanEntry
        for audit in self._at_end:
            reason: str | None = _skip_reason(audit=audit, plan=plan, unbuilt=unbuilt)
            if reason is None:
                runnable.append(audit)
                continue
            skipped.append(
                skipped_end_audit(
                    audit=audit,
                    not_run=audit.name in plan.audits_not_run,
                    skip_reason=reason,
                    run_id=self._run_id,
                )
            )
        ran: tuple[AuditExecutionResult, ...] = ()
        if runnable:
            ran = run_end_audits(
                end_audits=tuple(runnable),
                adapter=self._planned()[1],
                connection=connection(),
                model_locations=plan.model_locations,
                seed_locations=plan.seed_locations,
                source_map=plan.source_map,
                run_id=self._run_id,
            )
        return (*self._results, *ran, *skipped)

    def _planned(self) -> tuple[PlanOutput, BaseAdapter]:
        if self._plan is None or self._adapter is None:
            raise ExecutorInputError("end audits run only within a planned build")
        return self._plan, self._adapter


def _skip_reason(
    *, audit: AuditPlanEntry, plan: PlanOutput, unbuilt: set[CompiledObjectKey]
) -> str | None:
    """Why an end-of-build audit doesn't run: a read the target lacks, or one not built."""

    if audit.name in plan.audits_not_run:
        missing: tuple[str, ...] = plan.audits_not_run[audit.name]
        verb: str = "which doesn't" if len(missing) == 1 else "which don't"
        return f"reads {', '.join(missing)}, {verb} exist in the target"
    not_built: CompiledObjectKey | None = next(
        (key for key in audit.scope_deps if key in unbuilt), None
    )
    return None if not_built is None else f"reads {not_built.name}, which was not built"
