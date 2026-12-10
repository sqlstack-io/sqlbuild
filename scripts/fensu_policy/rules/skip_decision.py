"""Rule keeping the decision of which nodes to skip in core's execution graph."""

from __future__ import annotations

from fensu import AnalyzerId, Family, Fault, Project, RuleContext, rule

from scripts.fensu_policy._helpers.unused_state import (
    confined_references,
    snapshot_deps_reference_lines,
)
from scripts.fensu_policy.constants import SNAPSHOT_DEPS_ALLOWED_PATHS


@rule(
    code="XSB082",
    family=Family.CUSTOM,
    slug="one-skip-decision",
    message="only core's execution graph walks published node deps to decide what a build skips",
    remediation=(
        "Seed core's execution graph with how upstream nodes ended and read its decision; only "
        "the files in allowed_paths, which publish, display or order by a node's deps without "
        "deciding what to skip, may read them."
    ),
    cacheable=False,
    analyzers=(AnalyzerId.RUST,),
    options=(SNAPSHOT_DEPS_ALLOWED_PATHS,),
)
def one_skip_decision(*, project: Project, ctx: RuleContext) -> list[Fault]:
    del project
    return confined_references(
        ctx=ctx,
        option=SNAPSHOT_DEPS_ALLOWED_PATHS,
        references=snapshot_deps_reference_lines,
        subject="a published node's deps",
    )
