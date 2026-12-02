from sqlbuild.assets import asset


@asset
def refund_feed(ctx):
    """Fails every time, so the group run has a root failure that holds back refund_summary."""
    raise RuntimeError("the refund feed is unreachable")
