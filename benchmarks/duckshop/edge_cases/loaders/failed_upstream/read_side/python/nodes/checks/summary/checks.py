from python.nodes.order_summary.asset import order_summary
from python.nodes.shared.notes import note

from sqlbuild.checks import check


@check(depends_on=order_summary)
def summary_check(ctx):
    """Check the summary."""
    note("summary_check")
    return ctx.pass_()
