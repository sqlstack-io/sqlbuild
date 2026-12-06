from python.nodes.first_feed.asset import first_feed
from python.nodes.second_feed.asset import second_feed
from python.nodes.shared.notes import note

from sqlbuild.assets import asset


@asset(depends_on=(first_feed, second_feed))
def combined_feed(ctx):
    """Combine both feeds."""
    note("combined_feed")
    return ctx.result(payload={"n": 2})
