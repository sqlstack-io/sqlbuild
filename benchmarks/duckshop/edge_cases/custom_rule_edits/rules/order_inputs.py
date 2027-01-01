from sqlbuild.rules import Finding, Model, Project, RuleContext, rule


@rule(code="XSQBRORDER001", message="Wrong input", remediation="Use orders.")
def order_inputs(*, model: Model, ctx: RuleContext) -> list[Finding]:
    inputs = ctx.graph.dependencies(model)
    if model.name == "totals" and [item.name for item in inputs] != ["orders"]:
        return [ctx.finding(subject=model)]
    if model.name == "totals" and "+ 3" in ctx.sql.for_model(model).expanded.source:
        names = ctx.columns.names(inputs[0])
        if names is None:
            raise ValueError("Expected order columns")
        if names[0] != "id":
            return [ctx.finding(subject=model)]
    return []


@rule(code="XSQBRORDER002", message="Unexpected region", remediation="Check the region.")
def order_regions(*, project: Project, ctx: RuleContext) -> list[Finding]:
    enums = {item.name for item in ctx.declarations.public_enums}
    models = {item.name: item for item in ctx.project.models}
    if "returns" not in models:
        return []
    mode = ctx.sql.for_model(models["returns"]).expanded.source
    if "'paused'" in mode:
        return []
    return [
        ctx.finding(subject=item)
        for item in models.values()
        if item.path.stem not in enums
        and "'west'" in ctx.sql.for_model(item).expanded.source
        and "'watch'" not in mode
    ]
