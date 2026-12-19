from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=(model("order_view"),))
def order_report(ctx):
    """Report on orders through the view, so it waits for orders in the same build."""
    return ctx.result(payload={"read": 1})
