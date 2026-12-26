"""Split TypeScript, Svelte and Rust sources into functions of normalised tokens."""

from __future__ import annotations

import re
from typing import Protocol

from scripts.dagnet_copies.constants import (
    ARROW_LOOKAHEAD,
    ARROW_STOPS,
    CLOSERS,
    OPENERS,
    RUST_KEYWORDS,
    RUST_SUFFIX,
    RUST_TOKEN,
    SVELTE_SCRIPT,
    SVELTE_SUFFIX,
    TS_KEYWORDS,
    TS_TOKEN,
    TYPE_BLOCK_AFTER,
)
from scripts.dagnet_copies.models import Function
from scripts.dagnet_copies.types import Keyword, Mark, Normalised


def functions_in(*, path: str, text: str) -> list[Function]:
    """The functions declared in one source file, with their bodies' normalised tokens."""
    if path.endswith(RUST_SUFFIX):
        return _rust_functions(
            path=path, tokens=_tokens(text=text, pattern=RUST_TOKEN, keywords=RUST_KEYWORDS)
        )
    if path.endswith(SVELTE_SUFFIX):
        text = "\n".join(SVELTE_SCRIPT.findall(text))
    return _ts_functions(
        path=path, tokens=_tokens(text=text, pattern=TS_TOKEN, keywords=TS_KEYWORDS)
    )


def _tokens(
    *, text: str, pattern: re.Pattern[str], keywords: frozenset[str]
) -> list[tuple[str, str]]:
    """Each token's kind and its own text; identifiers become `ID`, literals `STR` and `NUM`."""
    tokens: list[tuple[str, str]] = []
    for match in pattern.finditer(text):
        found: dict[str, str | None] = match.groupdict()
        word: str = found["word"] or ""
        if found["literal"]:
            tokens.append((Normalised.TEXT, ""))
        elif found.get("lifetime"):
            tokens.append((Normalised.LIFETIME, ""))
        elif word:
            tokens.append((word if word in keywords else Normalised.IDENTIFIER, word))
        elif found["number"]:
            tokens.append((Normalised.NUMBER, ""))
        elif found["mark"]:
            tokens.append((found["mark"], ""))
    return tokens


def _body_end(*, tokens: list[tuple[str, str]], start: int) -> int | None:
    """The index just past the block opening at `start`, or None when it never closes."""
    depth: int = 0
    for index in range(start, len(tokens)):
        kind: str = tokens[index][0]
        if kind == Mark.OPEN_BLOCK:
            depth += 1
        elif kind == Mark.CLOSE_BLOCK:
            depth -= 1
            if depth == 0:
                return index + 1
    return None


def _function(
    *, path: str, name: str, tokens: list[tuple[str, str]], start: int, body: int
) -> Function | None:
    """The function declared at `start` whose body opens at `body`."""
    end: int | None = _body_end(tokens=tokens, start=body)
    if end is None:
        return None
    return Function(path=path, name=name, tokens=tuple(kind for kind, _ in tokens[start:end]))


def _named(*, tokens: list[tuple[str, str]], index: int) -> bool:
    """Whether an identifier follows the token at `index`."""
    return index + 1 < len(tokens) and tokens[index + 1][0] == Normalised.IDENTIFIER


class _BodyOf(Protocol):
    """Finds a function's body brace from its keyword's kind and index."""

    def __call__(self, *, kind: str, index: int) -> int | None: ...


def _functions(
    *,
    path: str,
    tokens: list[tuple[str, str]],
    body_of: _BodyOf,
) -> list[Function]:
    """Named functions whose body `body_of` finds from the keyword's kind and index, or skips."""
    found: list[Function] = []
    for index, (kind, _) in enumerate(tokens):
        if not _named(tokens=tokens, index=index):
            continue
        body: int | None = body_of(kind=kind, index=index)
        function: Function | None = (
            None
            if body is None
            else _function(
                path=path, name=tokens[index + 1][1], tokens=tokens, start=index, body=body
            )
        )
        if function:
            found.append(function)
    return found


def _rust_functions(*, path: str, tokens: list[tuple[str, str]]) -> list[Function]:
    """The Rust `fn` items with bodies; declarations without one are left out."""
    return _functions(
        path=path,
        tokens=tokens,
        body_of=lambda *, kind, index: (
            _block_after_signature(tokens=tokens, start=index + 2)
            if kind == Keyword.RUST_FUNCTION
            else None
        ),
    )


def _block_after_signature(*, tokens: list[tuple[str, str]], start: int) -> int | None:
    """The body brace of a Rust signature starting at `start`, or None for a bodiless one."""
    depth: int = 0
    for index in range(start, len(tokens)):
        mark: str = tokens[index][0]
        if mark in OPENERS:
            depth += 1
        elif mark in CLOSERS:
            depth -= 1
        elif depth == 0 and mark == Mark.STATEMENT_END:
            return None
        elif depth == 0 and mark == Mark.OPEN_BLOCK:
            return index
    return None


def _ts_functions(*, path: str, tokens: list[tuple[str, str]]) -> list[Function]:
    """`function` declarations and `const` arrow functions with block bodies."""

    def body_of(*, kind: str, index: int) -> int | None:
        if kind == Keyword.TS_FUNCTION:
            return _ts_block_after_parameters(tokens=tokens, start=index + 2)
        if kind == Keyword.TS_CONSTANT:
            return _ts_arrow_block(tokens=tokens, start=index + 2)
        return None

    return _functions(path=path, tokens=tokens, body_of=body_of)


def _ts_block_after_parameters(*, tokens: list[tuple[str, str]], start: int) -> int | None:
    """The body brace of a declaration whose type parameters and parameters start at `start`."""
    depth: int = 0
    index: int = start
    while index < len(tokens):
        mark: str = tokens[index][0]
        object_type: bool = mark == Mark.OPEN_BLOCK and (
            depth > 0 or tokens[index - 1][0] in TYPE_BLOCK_AFTER
        )
        if object_type:
            end: int | None = _body_end(tokens=tokens, start=index)
            if end is None:
                return None
            index = end
            continue
        if mark in OPENERS:
            depth += 1
        elif mark in CLOSERS:
            depth -= 1
        elif depth == 0 and mark == Mark.STATEMENT_END:
            return None
        elif depth == 0 and mark == Mark.OPEN_BLOCK:
            return index
        index += 1
    return None


def _ts_arrow_block(*, tokens: list[tuple[str, str]], start: int) -> int | None:
    """The body brace of `const name = (...) => {`, with an optional type annotation and `async`."""
    index: int = start
    if index < len(tokens) and tokens[index][0] == Mark.TYPE_COLON:
        while index < len(tokens) and tokens[index][0] != Mark.ASSIGN:
            index += 1
    if index >= len(tokens) or tokens[index][0] != Mark.ASSIGN:
        return None
    index += 1
    if index < len(tokens) and tokens[index][0] == Keyword.ASYNC:
        index += 1
    parameters_end: int | None = _arrow_parameters_end(tokens=tokens, start=index)
    if parameters_end is None:
        return None
    for arrow in range(parameters_end, min(parameters_end + ARROW_LOOKAHEAD, len(tokens))):
        if tokens[arrow][0] == Mark.ARROW:
            opens_block: bool = arrow + 1 < len(tokens) and tokens[arrow + 1][0] == Mark.OPEN_BLOCK
            return arrow + 1 if opens_block else None
        if tokens[arrow][0] in ARROW_STOPS:
            return None
    return None


def _arrow_parameters_end(*, tokens: list[tuple[str, str]], start: int) -> int | None:
    """Just past an arrow function's one bare parameter or parenthesised parameters."""
    if start >= len(tokens):
        return None
    if tokens[start][0] == Normalised.IDENTIFIER:
        return start + 1
    if tokens[start][0] != Mark.OPEN_PARENTHESIS:
        return None
    depth: int = 0
    for index in range(start, len(tokens)):
        depth += tokens[index][0] == Mark.OPEN_PARENTHESIS
        depth -= tokens[index][0] == Mark.CLOSE_PARENTHESIS
        if depth == 0:
            return index + 1
    return len(tokens)
