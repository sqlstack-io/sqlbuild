from python.nodes.clean.asset import clean_orders
from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset(depends_on=[clean_orders])
def stage_orders(ctx):
    """Stage orders in the bucket."""
    note("stage_orders")
    return ctx.result(payload={"n": 3})
