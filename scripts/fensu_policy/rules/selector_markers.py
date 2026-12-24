"""Rust planner rule keeping selector + marker parsing in its one owner."""

from __future__ import annotations

from fensu import AnalyzerId, Family, Fault, File, RuleContext, rule

from scripts.fensu_policy._helpers.canonical_operations import (
    is_checked_planner_source,
    selector_marker_lines,
)


@rule(
    code="XSB086",
    family=Family.CUSTOM,
    slug="native-selector-marker-parsing",
    message="planner selector + markers must be parsed by split_selector_expansion",
    remediation="Call planner_selection::main::split_selector_expansion.",
    analyzers=(AnalyzerId.RUST,),
)
def native_selector_marker_parsing(*, file: File, ctx: RuleContext) -> list[Fault]:
    del file
    path: str = "/".join(ctx.repo_relative_parts())
    if not is_checked_planner_source(path=path):
        return []
    return [
        ctx.fault_for(path=ctx.path, line=line, column=0)
        for line in selector_marker_lines(source=ctx.source)
    ]
