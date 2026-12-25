"""Canonical-operation predicates for SQLBuild custom rules."""

import ast
import re

from fensu import ComparisonFact, NamedCallFact

from scripts.fensu_policy.constants import (
    ATTRIBUTE_REFERENCE_KIND,
    DBT_REF_ATTRIBUTE_NAME,
    FAILURE_RECORD_CLASS_NAME,
    NODE_RESULT_FAILURE_FIELDS,
    NODE_RESULT_RECORD_FIELD,
    NODE_RESULT_STATUS_FIELDS,
    PLANNER_PATH_PREFIX,
    PLANNER_SELECTOR_MARKER_OWNERS,
    REPLACE_CALL_NAMES,
    RUST_SELECTOR_MARKER_CALL,
    RUST_TEST_DIRECTORY,
    RUST_TEST_FILE_NAME,
    RUST_TEST_MODULE_MARKER,
    SELECTOR_MARKER,
    SELECTOR_STRING_METHOD_NAMES,
    SETTLED_NODE_STATUSES,
    SQL_REFERENCE_KIND_CLASS_NAME,
    STRING_LITERAL_KIND,
)


def comparison_uses_dbt_ref(*, comparison: ComparisonFact) -> bool:
    """Return whether a comparison directly references the dbt ref kind."""

    return any(
        reference is not None
        and reference.base_name == DBT_REF_ATTRIBUTE_NAME
        and reference.receiver_base_name == SQL_REFERENCE_KIND_CLASS_NAME
        for reference in comparison.operand_references
    )


def call_parses_selector_marker(*, call: NamedCallFact) -> bool:
    """Return whether an attribute call parses a literal selector marker."""

    if (
        call.reference is None
        or call.reference.kind != ATTRIBUTE_REFERENCE_KIND
        or call.reference.base_name not in SELECTOR_STRING_METHOD_NAMES
    ):
        return False
    return any(
        argument.position == 0
        and argument.kind == STRING_LITERAL_KIND
        and argument.value == SELECTOR_MARKER
        for argument in call.literal_arguments
    )


def is_checked_planner_source(*, path: str) -> bool:
    """Whether `path` is non-test Rust planner source outside the selector marker owner."""

    parts: list[str] = path.split("/")
    return (
        path.startswith(PLANNER_PATH_PREFIX)
        and path.endswith(".rs")
        and path not in PLANNER_SELECTOR_MARKER_OWNERS
        and RUST_TEST_DIRECTORY not in parts[:-1]
        and parts[-1] != RUST_TEST_FILE_NAME
    )


def selector_marker_lines(*, source: str) -> list[int]:
    """Lines of Rust `source`, before its tests, passing a selector marker to a string method."""

    call: re.Pattern[str] = re.compile(RUST_SELECTOR_MARKER_CALL)
    found: list[int] = []
    number: int
    line: str
    for number, line in enumerate(source.splitlines(), start=1):
        if line.strip().startswith(RUST_TEST_MODULE_MARKER):
            break
        if call.search(line.split("//", 1)[0]):
            found.append(number)
    return found


def unrecorded_failures(
    *, tree: ast.Module, exempt_functions: frozenset[str] = frozenset()
) -> list[ast.Call]:
    """Calls that could record a failed node result without going through `failed_result`."""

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
            or NODE_RESULT_RECORD_FIELD in keywords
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
