"""Where Python, Rust and the docs site define diagnostic codes."""

from __future__ import annotations

import ast
import re

from scripts.diagnostic_codes.constants import (
    CODE_PATTERN,
    DOCS_ROW_PATTERN,
    FENCE,
    NEWLINE,
    RUST_CONSTANT_PATTERN,
)
from scripts.diagnostic_codes.models import CodeDefinition


def python_definitions(*, location: str, text: str) -> tuple[CodeDefinition, ...]:
    """Module constants and class attributes, named `Class.attribute`, whose value is a code."""
    definitions: list[CodeDefinition] = []
    for node in ast.parse(text).body:
        statements: list[tuple[str, ast.stmt]] = (
            [(f"{node.name}.", statement) for statement in node.body]
            if isinstance(node, ast.ClassDef)
            else [("", node)]
        )
        for owner, statement in statements:
            named: tuple[str, str] | None = _named_code(statement)
            if named is not None:
                definitions.append(
                    CodeDefinition(
                        code=named[1],
                        name=f"{owner}{named[0]}",
                        location=f"{location}:{statement.lineno}",
                    )
                )
    return tuple(definitions)


def rust_definitions(*, location: str, text: str) -> tuple[CodeDefinition, ...]:
    """`const NAME: &str = "X123";` items, wherever they are declared."""
    return tuple(
        CodeDefinition(
            code=match["code"],
            name=match["name"],
            location=f"{location}:{text.count(NEWLINE, 0, match.start()) + 1}",
        )
        for match in RUST_CONSTANT_PATTERN.finditer(text)
    )


def docs_rows(*, location: str, text: str) -> tuple[CodeDefinition, ...]:
    """Table rows that open with a code, such as `| `X123` | meaning |`, outside fenced blocks."""
    rows: list[CodeDefinition] = []
    fenced: bool = False
    for number, line in enumerate(text.splitlines(), start=1):
        if line.lstrip().startswith(FENCE):
            fenced = not fenced
            continue
        match: re.Match[str] | None = None if fenced else DOCS_ROW_PATTERN.match(line)
        if match is not None:
            rows.append(
                CodeDefinition(code=match["code"], name="", location=f"{location}:{number}")
            )
    return tuple(rows)


def _named_code(node: ast.stmt) -> tuple[str, str] | None:
    """The name and code of `NAME = "X123"` or `NAME: str = "X123"`, or None."""
    target: ast.expr
    value: ast.expr
    if isinstance(node, ast.Assign) and len(node.targets) == 1:
        target, value = node.targets[0], node.value
    elif isinstance(node, ast.AnnAssign) and node.value is not None:
        target, value = node.target, node.value
    else:
        return None
    if not isinstance(target, ast.Name) or not isinstance(value, ast.Constant):
        return None
    if not isinstance(value.value, str) or CODE_PATTERN.fullmatch(value.value) is None:
        return None
    return target.id, value.value
