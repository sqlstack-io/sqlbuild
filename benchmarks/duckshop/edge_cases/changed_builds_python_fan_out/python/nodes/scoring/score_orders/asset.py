"""Score orders with the shared fulfilment rates."""

from python.nodes.shared.rates import rate_table
from sqlbuild.assets import AssetContext, asset


@asset(description="Score orders with the shared fulfilment rates.")
def score_orders(ctx: AssetContext) -> None:
    """Score orders."""
    _ = rate_table()
