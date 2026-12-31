def column_count(ctx, name: str) -> str:
    return str(len(ctx.columns(ref=name)))
