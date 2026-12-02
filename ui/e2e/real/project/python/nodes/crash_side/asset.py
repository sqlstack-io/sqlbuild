from sqlbuild.assets import asset


@asset
def crash_side(ctx):
    """Reads nothing upstream, so it builds whatever happens to crash_job."""
    return ctx.result(metadata={"built": True})
