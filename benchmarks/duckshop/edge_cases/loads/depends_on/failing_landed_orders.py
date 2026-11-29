"""A loader the load runs after, failing, so the load and what reads it are skipped."""

from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def landed_orders(ctx):
    """Fail before loading anything."""

    raise RuntimeError("landing failed")
