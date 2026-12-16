"""Payments one a day from 2026-01-01, loaded by the window each load reads, which it notes."""

import datetime
import os
import pathlib

from sqlbuild.loaders import loader

PAID_AT = [datetime.datetime(2026, 1, day, 9) for day in (1, 2, 3)]


@loader(write_strategy="delete_insert", cursor_column="paid_at")
def raw_payments(ctx):
    """The payments in the load's window."""
    with pathlib.Path(os.environ["WINDOWS_FILE"]).open("a") as windows:
        windows.write(f"{ctx.cursor_value}|{ctx.cursor_end}\n")
    start, end = (
        None if value is None else str(value).replace("T", " ")[:19]
        for value in (ctx.cursor_value, ctx.cursor_end)
    )
    return [
        {"payment_id": index, "paid_at": paid_at}
        for index, paid_at in enumerate(PAID_AT, start=1)
        if (start is None or str(paid_at) >= start) and (end is None or str(paid_at) < end)
    ]
