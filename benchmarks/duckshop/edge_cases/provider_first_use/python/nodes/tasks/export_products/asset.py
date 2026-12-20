from python.providers.slow_client.provider import SlowClient

from sqlbuild.assets import asset


@asset
def export_products(ctx, slow_client: SlowClient):
    """Export products through the shared slow client."""
    slow_client.mark("use")
