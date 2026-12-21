"""A planned sink's connection, kind, settings, tables, write strategy and cursor flag."""

type SinkWrites = tuple[
    str, str | None, dict[str, object], tuple[tuple[str | None, str, str], ...], str | None, bool
]
