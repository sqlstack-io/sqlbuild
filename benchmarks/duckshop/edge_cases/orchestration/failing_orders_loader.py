"""A loader whose partner feed is down. A job that selects only the model reading its source still
loads it, so the model is held back by the failed load, and a later group member built on that model
is blocked, naming the load."""

from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def raw_orders(ctx):
    """Load partner orders."""
    raise RuntimeError("the partner feed is down")
