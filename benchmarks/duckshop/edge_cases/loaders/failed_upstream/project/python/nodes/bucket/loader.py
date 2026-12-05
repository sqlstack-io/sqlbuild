import os

from python.nodes.shared.notes import note
from python.nodes.stage.asset import stage_orders

from sqlbuild.loaders import loader


@loader(naming="source", depends_on=(stage_orders,), write_strategy="replace")
def bucket_orders(ctx):
    """Load the bucket's orders."""
    note("bucket_orders")
    if os.environ.get("FAIL_LOAD"):
        raise RuntimeError("bucket offline")
    return [{"order_id": 1}]
