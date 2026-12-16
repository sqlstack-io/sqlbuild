"""A loader without a cursor beside loaders whose cursor_column takes a backfill's window."""

from sqlbuild.loaders import loader

PAYMENT_SEQUENCES = [1, 2, 3, 4, 5]


@loader(write_strategy="replace")
def raw_orders(ctx):
    """Every order in the export."""
    return [{"order_id": order_id} for order_id in (11, 12, 13)]


@loader(write_strategy="delete_insert", cursor_column="payment_seq")
def raw_payments(ctx):
    """The payments in the load's window."""
    start = None if ctx.cursor_value is None else int(ctx.cursor_value)
    end = None if ctx.cursor_end is None else int(ctx.cursor_end)
    return [
        {"payment_seq": seq}
        for seq in PAYMENT_SEQUENCES
        if (start is None or seq >= start) and (end is None or seq < end)
    ]


@loader(write_strategy="delete_insert", cursor_column="refund_seq")
def staged_refunds(ctx):
    """Refunds staged in the load's window, for other loaders to read; no source declares them."""
    start = None if ctx.cursor_value is None else int(ctx.cursor_value)
    end = None if ctx.cursor_end is None else int(ctx.cursor_end)
    return [
        {"refund_seq": seq}
        for seq in PAYMENT_SEQUENCES
        if (start is None or seq >= start) and (end is None or seq < end)
    ]
