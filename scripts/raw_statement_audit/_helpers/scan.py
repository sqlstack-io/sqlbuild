"""Find raw statement calls in one module's functions."""

from __future__ import annotations

import ast

from scripts.raw_statement_audit.constants import (
    APPROVED_BOUNDARIES,
    RAW_FACTORY_METHODS,
    RAW_RECEIVERS,
    STATEMENT_METHODS,
)


def collect_functions(tree: ast.Module) -> tuple[tuple[str, ast.FunctionDef], ...]:
    functions: list[tuple[str, ast.FunctionDef]] = []
    for node in tree.body:
        if isinstance(node, ast.FunctionDef):
            functions.append((node.name, node))
        if isinstance(node, ast.ClassDef):
            for member in node.body:
                if isinstance(member, ast.FunctionDef):
                    functions.append((f"{node.name}.{member.name}", member))
    return tuple(functions)


def _expression_is_raw(*, expression: ast.expr, aliases: set[str]) -> bool:
    if isinstance(expression, ast.Name):
        return expression.id in RAW_RECEIVERS or expression.id in aliases
    if isinstance(expression, ast.Attribute):
        return expression.attr in RAW_RECEIVERS or _expression_is_raw(
            expression=expression.value, aliases=aliases
        )
    return (
        isinstance(expression, ast.Call)
        and isinstance(expression.func, ast.Attribute)
        and expression.func.attr in RAW_FACTORY_METHODS
        and _expression_is_raw(expression=expression.func.value, aliases=aliases)
    )


def _raw_aliases(*, function: ast.FunctionDef) -> set[str]:
    aliases: set[str] = set()
    for node in ast.walk(function):
        target: ast.expr | None = None
        value: ast.expr | None = None
        if isinstance(node, ast.Assign) and len(node.targets) == 1:
            target = node.targets[0]
            value = node.value
        if isinstance(node, ast.AnnAssign):
            target = node.target
            value = node.value
        if (
            isinstance(target, ast.Name)
            and value is not None
            and _expression_is_raw(expression=value, aliases=aliases)
        ):
            aliases.add(target.id)
    return aliases


def function_violations(
    *, relative_path: str, qualified_name: str, function: ast.FunctionDef
) -> tuple[str, ...]:
    aliases: set[str] = _raw_aliases(function=function)
    approved: frozenset[tuple[str, str]] = APPROVED_BOUNDARIES.get(relative_path, frozenset())
    violations: list[str] = []
    for node in ast.walk(function):
        if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Attribute):
            continue
        if node.func.attr not in STATEMENT_METHODS:
            continue
        if not _expression_is_raw(expression=node.func.value, aliases=aliases):
            continue
        if (qualified_name, node.func.attr) not in approved:
            violations.append(f"{relative_path}:{node.lineno}")
    return tuple(violations)
