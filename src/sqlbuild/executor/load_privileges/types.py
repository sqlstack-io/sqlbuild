"""A planned sink's connection, kind, settings, `(database, schema, table)`s and write strategy."""

type SinkWrites = tuple[
    str, str | None, dict[str, object], tuple[tuple[str | None, str, str], ...], str | None
]
