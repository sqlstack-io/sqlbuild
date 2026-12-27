"""Token kinds the DagNet copy check reads functions by."""

from __future__ import annotations

from enum import StrEnum


class Normalised(StrEnum):
    """What a renamed identifier or a literal becomes, so a renamed copy still matches."""

    IDENTIFIER = "ID"
    TEXT = "STR"
    NUMBER = "NUM"
    LIFETIME = "LIFETIME"


class Keyword(StrEnum):
    """Keywords that open a function the check reads."""

    RUST_FUNCTION = "fn"
    TS_FUNCTION = "function"
    TS_CONSTANT = "const"
    ASYNC = "async"


class Mark(StrEnum):
    """Punctuation that shapes a declaration."""

    OPEN_BLOCK = "{"
    CLOSE_BLOCK = "}"
    OPEN_PARENTHESIS = "("
    CLOSE_PARENTHESIS = ")"
    OPEN_BRACKET = "["
    CLOSE_BRACKET = "]"
    STATEMENT_END = ";"
    TYPE_COLON = ":"
    ASSIGN = "="
    ARROW = "=>"
    TYPE_OPEN = "<"
    COMMA = ","
    UNION = "|"
    INTERSECTION = "&"
