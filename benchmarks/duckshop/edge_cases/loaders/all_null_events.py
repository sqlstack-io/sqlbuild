"""Events whose note is empty in every row: polars hands the note over as an Arrow column of type
Null, and the load still creates it with the type the source declares."""

import polars as pl

from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def raw_events(ctx):
    """Events with no notes yet."""
    yield pl.DataFrame({"event_id": [1, 2], "note": [None, None]})
