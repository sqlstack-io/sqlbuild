"""The same asset failing, so its load and what reads the load are skipped."""

from sqlbuild.assets import asset


@asset()
def export_orders(ctx):
    """Fail before exporting anything."""

    raise RuntimeError("export failed")
