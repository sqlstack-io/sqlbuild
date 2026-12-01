"""An asset that exports a model another group member builds; when that member fails, the asset is
skipped because of it."""

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(description="Exports broken orders.", depends_on=model("broken_orders"))
def export_orders(ctx):
    return None
