"""A loader that loads an asset's export back. When the asset is skipped, the loader must be skipped
unrun; it leaves `raw_exports.called` beside itself if its function ever runs."""

from pathlib import Path

from python.nodes.assets.export_orders.asset import export_orders

from sqlbuild.loaders import loader


@loader(depends_on=[export_orders], write_strategy="replace")
def raw_exports(ctx):
    """Load the export back."""
    Path(__file__).with_name("raw_exports.called").write_text("called")
    return [{"amount": 1}]
