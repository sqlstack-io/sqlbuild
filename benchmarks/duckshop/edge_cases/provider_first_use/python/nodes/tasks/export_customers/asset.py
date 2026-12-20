from python.providers.slow_client.provider import SlowClient

from sqlbuild.assets import asset


@asset
def export_customers(ctx, slow_client: SlowClient):
    """Export customers through the shared slow client."""
    slow_client.mark("use")
