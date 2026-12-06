from python.nodes.shared.notes import note

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("broken_model"))
def after_asset(ctx):
    """Read the broken model."""
    note("after_asset")
    return ctx.result()
