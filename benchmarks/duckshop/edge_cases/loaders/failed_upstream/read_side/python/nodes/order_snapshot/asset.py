import os

from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("orders"))
def order_snapshot(ctx):
    """Snapshot the orders the warehouse holds."""
    note("order_snapshot")
    if os.environ.get("FAIL_SNAPSHOT"):
        raise RuntimeError("snapshot store offline")
    return ctx.result(payload={"n": 1})
