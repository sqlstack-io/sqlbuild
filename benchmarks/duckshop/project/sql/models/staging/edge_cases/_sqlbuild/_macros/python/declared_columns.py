"""Select a source's columns from its declarations instead of restating them."""

import re


def declared_snake_case(ctx, source: str) -> str:
    """Each declared column but load stamps, cast to its declared type under a snake_case alias."""
    items = []
    for name, sql_type in ctx.columns(source=source):
        if name.startswith("_"):
            continue
        alias = re.sub(r"(?<!^)(?=[A-Z])", "_", name.strip('"')).lower()
        items.append(f"s.{name}::{sql_type} AS {alias}")
    return ",\n    ".join(items)
