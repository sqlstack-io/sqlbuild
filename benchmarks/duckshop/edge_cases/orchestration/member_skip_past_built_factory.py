"""A feed member's Python nodes, made in a factory loop: one of the feeds skips itself in
SKIP_MODE, softly unless it says hard, and the other succeeds unless it is listed in FAILING. A
fan-in reads both, and a loader sits behind it; a step reads only the skipped feed, a chain reads
the step, and the chain's loader reads the chain. Views over the two loaded sources sit beside
them, and later members read those views. After a soft skip the fan-in still runs, the chain and
its loader skip, and the chain's view reads its source while the table is there; after a hard
skip nothing behind the skipped feed runs. A chain that also reads an unmanaged source in
CHAIN_READS makes the chain's loader a round trip, which loads after the SQL; while the file
PRESENT_FLAG names exists, the absent feed arrives too, as on a day before it went missing."""

from pathlib import Path

from sqlbuild import refs
from sqlbuild.assets import asset
from sqlbuild.factories import factory
from sqlbuild.loaders import loader

FEEDS = ("absent", "present")
FAILING: tuple[str, ...] = ()
CHAIN_READS: tuple[str, ...] = ()
PRESENT_FLAG: str = ""
SKIP_MODE: str = "soft"


@factory
def feed_pipeline():
    feeds = []
    for name in FEEDS:

        @asset(name=f"feed_{name}")
        def feed(ctx, name=name):
            """One feed of the loop; the absent one skips itself in SKIP_MODE."""
            if name in FAILING:
                raise RuntimeError(f"feed {name} is unreadable")
            if name == "absent" and not (PRESENT_FLAG and Path(PRESENT_FLAG).exists()):
                return ctx.skip(reason="feed absent today", mode=SKIP_MODE)
            return ctx.result(materialized=True)

        feeds.append(feed)

    @asset(name="feed_fan_in", depends_on=feeds)
    def fan_in(ctx):
        """Both feeds together."""
        return ctx.result(materialized=True)

    @asset(name="feed_step", depends_on=[feeds[0]])
    def step(ctx):
        """The absent feed alone."""
        return ctx.result(materialized=True)

    @asset(name="feed_chain", depends_on=[step, *map(refs.source, CHAIN_READS)])
    def chain(ctx):
        """The step after the absent feed."""
        return ctx.result(materialized=True)

    @loader(name="raw_fan", write_strategy="replace", depends_on=[fan_in])
    def load_fan(ctx):
        """Rows behind the fan-in."""
        return [{"row_id": 1}]

    @loader(name="raw_chain", write_strategy="replace", depends_on=[chain])
    def load_chain(ctx):
        """Rows behind the chain."""
        return [{"row_id": 2}]

    return [*feeds, fan_in, step, chain, load_fan, load_chain]
