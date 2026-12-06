from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset()
def broken_asset(ctx):
    """Fail."""
    note("broken_asset")
    raise RuntimeError("broken")
