"""A feed member's Python nodes, made in a factory loop: one of the feeds skips itself softly,
the other succeeds. A fan-in reads both, so it still runs, as does the loader behind it; a chain
asset reads only the skipped feed, so it and its loader skip. Views over the two loaded sources
sit beside them, and later members read those views."""

from sqlbuild.assets import asset
from sqlbuild.factories import factory
from sqlbuild.loaders import loader

FEEDS = ("absent", "present")


@factory
def feed_pipeline():
    feeds = []
    for name in FEEDS:

        @asset(name=f"feed_{name}")
        def feed(ctx, name=name):
            """One feed of the loop; the absent one skips itself softly."""
            if name == "absent":
                return ctx.skip(reason="feed absent today")
            return ctx.result(materialized=True)

        feeds.append(feed)

    @asset(name="feed_fan_in", depends_on=feeds)
    def fan_in(ctx):
        """Both feeds together."""
        return ctx.result(materialized=True)

    @asset(name="feed_chain", depends_on=[feeds[0]])
    def chain(ctx):
        """The absent feed alone."""
        return ctx.result(materialized=True)

    @loader(name="raw_fan", write_strategy="replace", depends_on=[fan_in])
    def load_fan(ctx):
        """Rows behind the fan-in."""
        return [{"row_id": 1}]

    @loader(name="raw_chain", write_strategy="replace", depends_on=[chain])
    def load_chain(ctx):
        """Rows behind the chain."""
        return [{"row_id": 2}]

    return [*feeds, fan_in, chain, load_fan, load_chain]
