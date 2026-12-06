from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=(model("fct_revenue"),))
def revenue_book(ctx):
    """Read revenue, which `--changed` holds back for the finance job."""
    note("revenue_book")
    return ctx.result(payload={"read": 1})
