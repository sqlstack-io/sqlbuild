"""Locate node results recorded as failed without the failure record that says why."""

from __future__ import annotations

import ast

from scripts.fensu_policy.constants import (
    FAILURE_RECORD_CLASS_NAME,
    NODE_RESULT_FAILURE_FIELDS,
    NODE_RESULT_STATUS_FIELDS,
    REPLACE_CALL_NAMES,
    SETTLED_NODE_STATUSES,
)


def unrecorded_failures(
    *, tree: ast.Module, exempt_functions: frozenset[str] = frozenset()
) -> list[ast.Call]:
    """Calls that could record a failed node result without going through `failed_result`.

    Flags a node result built with a status that is not plainly settled, with a positional
    argument, or with a `**` splat and no explicit status; a `replace` that sets a status that is
    not plainly settled or sets a field the failure record fills, outside `exempt_functions`; and
    any direct `FailureRecord(...)`. A `**` splat passed to `replace` stays a dynamic limit.
    """

    return [
        call
        for call, function in _calls(node=tree, function=None)
        if _records_unexplained_failure(call=call, exempt=function in exempt_functions)
    ]


def _calls(*, node: ast.AST, function: str | None) -> list[tuple[ast.Call, str | None]]:
    """Every call under `node`, with the name of the innermost function it is in."""

    found: list[tuple[ast.Call, str | None]] = []
    child: ast.AST
    for child in ast.iter_child_nodes(node):
        inner: str | None = (
            child.name if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef)) else function
        )
        if isinstance(child, ast.Call):
            found.append((child, function))
        found.extend(_calls(node=child, function=inner))
    return found


def _records_unexplained_failure(*, call: ast.Call, exempt: bool) -> bool:
    name: str | None = _call_name(call=call)
    if name == FAILURE_RECORD_CLASS_NAME:
        return True
    if name in NODE_RESULT_STATUS_FIELDS:
        status_field: str = NODE_RESULT_STATUS_FIELDS[name]
        keywords: dict[str | None, ast.expr] = {
            keyword.arg: keyword.value for keyword in call.keywords
        }
        status: ast.expr | None = keywords.get(status_field)
        return (
            bool(call.args)
            or "failure" in keywords
            or (status is None and None in keywords)
            or (status is not None and not _settled(value=status))
        )
    if name in REPLACE_CALL_NAMES and not exempt:
        return any(
            keyword.arg in NODE_RESULT_FAILURE_FIELDS
            or (
                keyword.arg in NODE_RESULT_STATUS_FIELDS.values()
                and not _settled(value=keyword.value)
            )
            for keyword in call.keywords
        )
    return False


def _settled(*, value: ast.expr) -> bool:
    """Whether `value` is a status that never means failure, such as `ExecutionStatus.SUCCESS`."""

    if isinstance(value, ast.IfExp):
        return _settled(value=value.body) and _settled(value=value.orelse)
    return isinstance(value, ast.Attribute) and value.attr in SETTLED_NODE_STATUSES


def _call_name(*, call: ast.Call) -> str | None:
    if isinstance(call.func, ast.Attribute):
        return call.func.attr
    if isinstance(call.func, ast.Name):
        return call.func.id
    return None
