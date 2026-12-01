from python.nodes.crash_after.asset import crash_after

from sqlbuild.assets import asset


@asset(depends_on=crash_after)
def crash_report(ctx):
    """Reads crash_after, which another job never built."""
    return ctx.result(metadata={"built": True})
