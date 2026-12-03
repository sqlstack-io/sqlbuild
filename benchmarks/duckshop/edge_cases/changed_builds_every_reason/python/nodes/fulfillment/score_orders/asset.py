"""Score orders for fulfilment."""

from sqlbuild.assets import AssetContext, asset


@asset(description="Score orders for fulfilment.")
def score_orders(ctx: AssetContext) -> None:
    """Score orders."""
