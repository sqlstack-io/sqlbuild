import os

from python.nodes.shared.notes import note

from sqlbuild.assets import SkipMode, asset


@asset()
def fetch_orders(ctx):
    """Fetch orders."""
    note("fetch_orders")
    if os.environ.get("FAIL_FETCH"):
        raise RuntimeError("partner offline")
    if os.environ.get("SKIP_FETCH"):
        return ctx.skip(reason="no new orders", mode=SkipMode.SOFT)
    return ctx.result(payload={"n": 1})
