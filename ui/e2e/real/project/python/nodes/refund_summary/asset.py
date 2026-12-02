from python.nodes.refund_feed.asset import refund_feed

from sqlbuild.assets import asset


@asset(depends_on=refund_feed)
def refund_summary(ctx):
    """Reads refund_feed, so it is skipped when the feed fails."""
    return ctx.result(metadata={"built": True})
