from python.nodes.return_feed.asset import return_feed

from sqlbuild.assets import asset


@asset(depends_on=return_feed)
def return_summary(ctx):
    """Reads return_feed, so it is skipped when the feed fails."""
    return ctx.result(metadata={"built": True})
