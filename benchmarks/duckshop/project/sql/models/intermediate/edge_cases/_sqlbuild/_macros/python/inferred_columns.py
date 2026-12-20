"""Select a model's columns from the ones the compiler infers for it instead of restating them."""


def inferred_copy(ctx, model: str) -> str:
    """Each column of a model that declares none, cast to its inferred type."""
    return ",\n    ".join(
        f"b.{name}::{sql_type} AS {name}" for name, sql_type in ctx.columns(ref=model)
    )
