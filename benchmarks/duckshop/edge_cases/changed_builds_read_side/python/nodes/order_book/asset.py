from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=(model("stg_orders"), model("stg_customers")))
def order_book(ctx):
    """Read staged orders, which `--changed` leaves unchanged, and staged customers."""
    note("order_book")
    return ctx.result(payload={"read": 2})
