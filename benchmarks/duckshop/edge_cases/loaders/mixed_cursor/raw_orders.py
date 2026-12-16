"""Orders from an export that has no cursor to bound a load, so every load reads all of them."""

import datetime
import json
import os
import pathlib

from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def raw_orders(ctx):
    """Every order in the export file."""
    export = json.loads(pathlib.Path(os.environ["ORDERS_FILE"]).read_text())
    return [
        {"order_id": order_id, "ordered_at": datetime.datetime.fromisoformat(ordered_at)}
        for order_id, ordered_at in export
    ]
