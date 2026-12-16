"""The end-of-build audits a build runs as soon as their reads are built, before what they gate."""

from __future__ import annotations

from dataclasses import dataclass, field

from sqlbuild._native import AuditPlanEntry, CompiledObjectKey, CompiledResourceType, PlanOutput


@dataclass(frozen=True)
class AuditGates:
    """Each gating audit by its scheduler key, and the edges it adds to the build's graph."""

    audits: dict[CompiledObjectKey, AuditPlanEntry] = field(default_factory=dict)
    upstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = field(default_factory=dict)
    downstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = field(
        default_factory=dict
    )


def audit_gates(
    *, plan: PlanOutput, end_audits: tuple[AuditPlanEntry, ...], run_audits: bool
) -> AuditGates:
    """The plan's gating audits: each waits for its planned reads, and its gated models wait for it."""

    if not run_audits or not plan.audit_gates:
        return AuditGates()
    planned: frozenset[CompiledObjectKey] = frozenset(plan.execution_order)
    audits: dict[CompiledObjectKey, AuditPlanEntry] = {}
    upstream: dict[CompiledObjectKey, list[CompiledObjectKey]] = {}
    downstream: dict[CompiledObjectKey, list[CompiledObjectKey]] = {}
    audit: AuditPlanEntry
    for audit in end_audits:
        gated: tuple[CompiledObjectKey, ...] = plan.audit_gates.get(audit.name, ())
        if not gated:
            continue
        key: CompiledObjectKey = CompiledObjectKey(CompiledResourceType.AUDIT, audit.name)
        audits[key] = audit
        reads: list[CompiledObjectKey] = [read for read in audit.scope_deps if read in planned]
        upstream[key] = reads
        downstream[key] = list(gated)
        node: CompiledObjectKey
        for node in reads:
            downstream.setdefault(node, []).append(key)
        for node in gated:
            upstream.setdefault(node, []).append(key)
    return AuditGates(
        audits=audits,
        upstream={node: tuple(keys) for node, keys in upstream.items()},
        downstream={node: tuple(keys) for node, keys in downstream.items()},
    )
