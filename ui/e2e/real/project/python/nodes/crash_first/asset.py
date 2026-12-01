from sqlbuild.assets import asset


@asset
def crash_first(ctx):
    """Builds before the worker is stopped."""
    return ctx.result(metadata={"built": True})
