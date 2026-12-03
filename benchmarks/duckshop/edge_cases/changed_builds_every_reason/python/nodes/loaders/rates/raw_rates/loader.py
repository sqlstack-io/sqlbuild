"""Shipping rates, loaded on every build."""

from sqlbuild.loaders import LoaderContext, loader


@loader(write_strategy="replace")
def raw_rates(ctx: LoaderContext) -> list[dict[str, object]]:
    """Load shipping rates."""
    return [{"rate": 5}]
