from python.nodes.bucket.loader import bucket_orders
from python.nodes.shared.notes import note

from sqlbuild.loaders import loader


@loader(naming="source", depends_on=(bucket_orders,), write_strategy="replace")
def bucket_totals(ctx):
    """Total the bucket's orders."""
    note("bucket_totals")
    return [{"total": 1}]
