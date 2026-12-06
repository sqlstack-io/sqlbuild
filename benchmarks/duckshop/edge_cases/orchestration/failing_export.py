"""An asset whose export fails. A loader in a later group member that loads the export back is
skipped unrun, naming the asset; when the asset only skips itself, the loader runs."""

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(description="Exports staged orders.", depends_on=model("stg_orders"))
def export_orders(ctx):
    raise RuntimeError("the export endpoint refused the orders")
