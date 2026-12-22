"""The export failing, so the load and what reads it skip."""

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(depends_on=model("prepare_orders"))
def export_orders(ctx):
    """Fail before exporting anything."""

    raise RuntimeError("export failed")
