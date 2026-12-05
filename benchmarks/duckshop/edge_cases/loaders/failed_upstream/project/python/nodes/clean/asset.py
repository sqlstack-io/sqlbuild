from python.nodes.fetch.asset import fetch_orders
from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset(depends_on=[fetch_orders])
def clean_orders(ctx):
    """Clean orders."""
    note("clean_orders")
    return ctx.result(payload={"n": 2})
