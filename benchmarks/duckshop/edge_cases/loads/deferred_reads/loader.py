import datetime

from sqlbuild.loaders import loader


@loader(write_strategy="append")
def lake__orders(ctx):
    """Orders landed from the lake, filling the source `lake__orders`."""
    return [{"id": 1, "amount": 100, "ordered_at": datetime.datetime(2026, 12, 1, 10)}]
