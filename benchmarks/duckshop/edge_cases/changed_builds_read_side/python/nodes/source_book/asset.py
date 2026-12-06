from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model, source


@asset(depends_on=(source("raw_orders"), model("stg_customers")))
def source_book(ctx):
    """Read raw orders as they stand, with no loader in the build, and staged customers."""
    note("source_book")
    return ctx.result(payload={"read": 2})
