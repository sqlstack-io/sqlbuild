from sqlbuild.loaders import loader


@loader(write_strategy="append")
def order_totals(ctx):
    """Order totals, spelled as the source spells them."""
    return [
        {
            "ID": 2,
            "x_return_rate:mean": 0.25,
            "to_": "warehouse",
            "LOADED_AT": "2026-11-01",
            "refund_share_P": 0.5,
            "New Metric": 7,
        }
    ]
