import os

from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset()
def fetch_orders(ctx):
    """Fetch orders."""
    note("fetch_orders")
    if os.environ.get("FAIL_FETCH"):
        raise RuntimeError("partner offline")
    return ctx.result(payload={"n": 1})
