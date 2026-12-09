"""Rules keeping the decision of which nodes to skip in core's execution graph, and of whether a
soft skip keeps a node's output in BuildVerdicts."""

from __future__ import annotations

from fensu import AnalyzerId, Family, Fault, Project, RuleContext, rule

from scripts.fensu_policy._helpers.unused_state import (
    confined_references,
    outcome_recording_reference_lines,
    snapshot_deps_reference_lines,
)
from scripts.fensu_policy.constants import (
    OUTCOME_RECORDING_ALLOWED_PATHS,
    SNAPSHOT_DEPS_ALLOWED_PATHS,
)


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


@rule(
    code="XSB083",
    family=Family.CUSTOM,
    slug="one-kept-decision",
    message=(
        "only BuildVerdicts records outcomes into core's execution graph, where it decides "
        "whether a soft-skipped load's relation still stands"
    ),
    remediation=(
        "Record a node's outcome through BuildVerdicts, whose stands decides whether a soft "
        "skip keeps what the node last produced; only the files in allowed_paths, which relay "
        "outcomes without deciding a soft skip, may import core's outcome-recording functions."
    ),
    cacheable=False,
    analyzers=(AnalyzerId.RUST,),
    options=(OUTCOME_RECORDING_ALLOWED_PATHS,),
)
def one_kept_decision(*, project: Project, ctx: RuleContext) -> list[Fault]:
    del project
    return confined_references(
        ctx=ctx,
        option=OUTCOME_RECORDING_ALLOWED_PATHS,
        references=outcome_recording_reference_lines,
        subject="core's outcome-recording functions",
    )
