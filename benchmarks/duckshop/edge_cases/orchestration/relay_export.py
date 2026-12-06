"""An asset that relays another asset's export. When that export has nothing new and skips softly,
this asset keeps what it last relayed and names the export as why; a loader in a later group member
that reads it still runs."""

from python.nodes.assets.export_orders.asset import export_orders

from sqlbuild.assets import asset


@asset(description="Relays the orders export.", depends_on=[export_orders])
def relay_export(ctx):
    return None
