import os

from python.nodes.shared.notes import note

from sqlbuild.assets import SkipMode, asset


@asset()
def second_feed(ctx):
    """Fetch the second feed."""
    note("second_feed")
    outcome = os.environ.get("SECOND_FEED")
    if outcome == "fail":
        raise RuntimeError("second feed offline")
    if outcome == "skip":
        return ctx.skip(reason="nothing new", mode=SkipMode.SOFT)
    return ctx.result(payload={"n": 1})
