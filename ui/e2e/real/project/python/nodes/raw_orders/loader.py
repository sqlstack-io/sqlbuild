from sqlbuild.loaders import loader


@loader(write_strategy="replace")
def raw_orders(ctx):
    """Orders from the shop's order API."""
    return [{"order_id": i, "customer_id": i % 7, "amount_minor": 1000 + i} for i in range(1, 21)]
