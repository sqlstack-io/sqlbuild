"""Score orders with the shared fulfilment rates."""

from sqlbuild.assets import AssetContext, asset

from python.nodes.shared.rates import rate_table


@asset(description="Score orders with the shared fulfilment rates.")
def score_orders(ctx: AssetContext) -> None:
    """Score orders."""
    _ = rate_table()
