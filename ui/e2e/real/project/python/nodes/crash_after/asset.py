from python.nodes.crash_wait.asset import crash_wait

from sqlbuild.assets import asset


@asset(depends_on=crash_wait)
def crash_after(ctx):
    """Never reached: its worker is stopped while crash_wait runs."""
    return ctx.result(metadata={"built": True})
