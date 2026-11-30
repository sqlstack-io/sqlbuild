from sqlbuild.assets import asset
from sqlbuild.refs import source


@asset(depends_on=source("raw_orders"))
def orders_ready(ctx):
    """Marks the day's orders as loaded."""
    return ctx.result(metadata={"ready": True})
