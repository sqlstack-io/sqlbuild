import os

from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("orders"))
def fetch_orders(ctx):
    """Fetch the orders the warehouse holds."""
    note("fetch_orders")
    if os.environ.get("FAIL_FETCH"):
        raise RuntimeError("partner offline")
    return ctx.result(payload={"n": 1})
