from sqlbuild.assets import asset


@asset
def return_feed(ctx):
    """Fails every time, a second root failure independent of refund_feed."""
    raise RuntimeError("the return feed is unreachable")
