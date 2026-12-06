from python.nodes.broken.asset import broken_asset
from python.nodes.shared.notes import note

from sqlbuild.loaders import loader


@loader(naming="source", depends_on=(broken_asset,), write_strategy="replace")
def after_loader(ctx):
    """Load after the broken asset."""
    note("after_loader")
    return [{"id": 1}]
