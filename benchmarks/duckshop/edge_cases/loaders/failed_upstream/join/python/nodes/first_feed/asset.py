import os
import time

from python.nodes.shared.notes import note

from sqlbuild.assets import SkipMode, asset


@asset()
def first_feed(ctx):
    """Fetch the first feed."""
    note("first_feed")
    outcome = os.environ.get("FIRST_FEED")
    if outcome == "fail_late":
        time.sleep(1)
    if outcome in {"fail", "fail_late"}:
        raise RuntimeError("first feed offline")
    if outcome == "skip":
        return ctx.skip(reason="nothing new", mode=SkipMode.SOFT)
    if outcome == "unrecordable":
        return ctx.result(payload={"n": {1}})
    return ctx.result(payload={"n": 1})
