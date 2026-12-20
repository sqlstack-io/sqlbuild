"""Read string literals in Rust source."""

from collections.abc import Iterator

from scripts.rust_source.constants import RUST_TOKEN_PATTERN


def rust_string_literals(source: str) -> Iterator[tuple[int, str, bool]]:
    """Each string literal's line, source spelling and whether it is raw."""

    for token in RUST_TOKEN_PATTERN.finditer(source):
        text: str | None = (
            token.group("raw") if token.group("raw") is not None else token.group("text")
        )
        if text is not None:
            yield source.count("\n", 0, token.start()) + 1, text, token.group("raw") is not None
