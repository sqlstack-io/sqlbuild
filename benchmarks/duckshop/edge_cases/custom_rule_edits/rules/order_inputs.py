from sqlbuild.rules import Finding, Model, Project, RuleContext, rule


@rule(code="XSQBRORDER001", message="Wrong input", remediation="Use orders.")
def order_inputs(*, model: Model, ctx: RuleContext) -> list[Finding]:
    inputs = ctx.graph.dependencies(model)
    if model.name == "totals" and [item.name for item in inputs] != ["orders"]:
        return [ctx.finding(subject=model)]
    return []


@rule(code="XSQBRORDER002", message="Unexpected region", remediation="Check the region.")
def order_regions(*, project: Project, ctx: RuleContext) -> list[Finding]:
    enums = {item.name for item in ctx.declarations.public_enums}
    return [
        ctx.finding(subject=item)
        for item in ctx.project.models
        if item.path.stem not in enums and "'west'" in ctx.sql.for_model(item).expanded.source
    ]
