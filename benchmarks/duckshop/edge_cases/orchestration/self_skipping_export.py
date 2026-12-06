"""An asset that exports staged orders and skips itself until its export is set up; a member whose
build holds only such assets succeeds, as `sqb build` does, because nothing failed."""

from sqlbuild.assets import asset
from sqlbuild.refs import model


@asset(description="Exports totals once the export is set up.", depends_on=model("stg_orders"))
def export_totals(ctx):
    return ctx.skip(reason="the export is not set up yet")
