from python.providers.slow_client.provider import SlowClient

from sqlbuild.assets import asset


@asset
def export_orders(ctx, slow_client: SlowClient):
    """Export orders through the shared slow client."""
    slow_client.mark("use")
