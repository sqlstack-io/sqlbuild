"""An asset whose export has nothing new: it skips softly, so what it last exported stands and the
nodes below it keep theirs, naming it as why."""

from sqlbuild.assets import SkipMode, asset
from sqlbuild.refs import model


@asset(description="Exports staged orders when there are new ones.", depends_on=model("stg_orders"))
def export_orders(ctx):
    return ctx.skip(reason="no new orders", mode=SkipMode.SOFT)
