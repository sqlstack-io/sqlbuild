"""A loader that runs after the export, for a load that depends on a round-trip loader."""

from python.nodes.export_orders.asset import export_orders

from sqlbuild.loaders import loader


@loader(write_strategy="replace", depends_on=[export_orders])
def ready_orders(ctx):
    """Stage one row once the export has run."""

    return [{"id": 1}]
