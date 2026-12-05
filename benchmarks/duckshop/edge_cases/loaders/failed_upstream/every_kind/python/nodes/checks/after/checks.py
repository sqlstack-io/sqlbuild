from python.nodes.shared.notes import note

from sqlbuild.checks import check
from sqlbuild.refs import model


@check(depends_on=model("broken_model"))
def after_check(ctx):
    """Check the broken model."""
    note("after_check")
    return ctx.pass_()
