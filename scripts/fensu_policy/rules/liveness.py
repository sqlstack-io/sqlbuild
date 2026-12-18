"""Keep scheduler and worker liveness independent of the control writer."""

from __future__ import annotations

from fensu import AnalyzerId, Family, Fault, Project, RuleContext, rule

from scripts.fensu_policy._helpers.unused_state import path_entry_faults, writer_access_lines
from scripts.fensu_policy.constants import LIVENESS_PATHS


@rule(
    code="XSB084",
    family=Family.CUSTOM,
    slug="control-writer-free-liveness",
    message="liveness paths must not access the control writer",
    remediation="Use Liveness for the fixed probe, renewal and heartbeat operations.",
    cacheable=False,
    analyzers=(AnalyzerId.RUST,),
    options=(LIVENESS_PATHS,),
)
def control_writer_free_liveness(*, project: Project, ctx: RuleContext) -> list[Fault]:
    del project
    return path_entry_faults(
        ctx=ctx,
        entries=(LIVENESS_PATHS, "liveness_paths", True),
        lines=writer_access_lines,
        stale=lambda prefix: f"liveness path {prefix} matches no Rust file; check the boundary",
    )
