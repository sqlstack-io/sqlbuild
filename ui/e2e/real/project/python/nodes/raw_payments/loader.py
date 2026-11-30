from sqlbuild.loaders import loader

# The test publishes a fix by setting this to False while a group run is under way.
BROKEN = True


@loader(write_strategy="replace")
def raw_payments(ctx):
    """Payments from the payment provider's API."""
    if BROKEN:
        raise ConnectionError("payment API answered 503 Service Unavailable")
    return [{"payment_id": i, "order_id": i, "amount_minor": 1000 + i} for i in range(1, 21)]
