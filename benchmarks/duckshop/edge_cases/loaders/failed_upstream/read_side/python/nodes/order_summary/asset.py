from python.nodes.order_snapshot.asset import order_snapshot
from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset(depends_on=order_snapshot)
def order_summary(ctx):
    """Summarise the snapshot."""
    note("order_summary")
    return ctx.result(payload={"n": 2})
