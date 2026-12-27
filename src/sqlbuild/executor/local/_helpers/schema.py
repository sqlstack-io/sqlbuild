"""The project's declared relations, column types and functions, for SQLBabel's schema."""

from __future__ import annotations

from collections.abc import Iterable
from pathlib import Path
from typing import Any

from sqlbuild._native import SqlReferenceKind
from sqlbuild.compiler.compile.types import FunctionLanguage

_PYTHON_LANGUAGE: str = "python"
_SQL_LANGUAGE: str = "sql"
_FUNCTION_REFERENCES: frozenset[str] = frozenset(
    {SqlReferenceKind.UDF, SqlReferenceKind.TABLE_FUNCTION}
)

type _Column = list[str] | dict[str, str | bool]


def project_schema(project: Any) -> dict[str, Any]:
    """Sources, seeds, models with typed columns, scalar Python and table-free SQL functions."""

    relations: dict[str, list[_Column]] = {}
    for source in getattr(project, "sources", ()):
        entry: Any = source.source_entry
        parts: tuple[str | None, ...] = (entry.database, entry.schema, entry.table or entry.name)
        relations.update(_typed_relation(parts=parts, columns=entry.columns))
    for resource in (*getattr(project, "seeds", ()), *getattr(project, "models", ())):
        place: Any = resource.destination
        if resource.schema_entry is not None:
            parts = (place.database, place.schema, place.name)
            relations.update(_typed_relation(parts=parts, columns=resource.schema_entry.columns))
    functions: tuple[Any, ...] = tuple(getattr(project, "functions", ()))
    return {
        "relations": relations,
        "functions": {
            **python_function_schema(python_functions(functions)),
            **{
                function_name(function): _sql_function_entry(function)
                for function in sql_functions(functions)
            },
        },
    }


def python_function_schema(functions: Iterable[Any]) -> dict[str, dict[str, Any]]:
    """Python functions as SQLBabel's schema declares them, by the name converted SQL calls."""

    return {function_name(function): _function_entry(function) for function in functions}


def python_functions(functions: Iterable[Any]) -> tuple[Any, ...]:
    """The scalar Python functions among `functions`: the ones SQLBabel converts calls to."""

    return tuple(
        function
        for function in functions
        if function.language == FunctionLanguage.PYTHON
        and not function.return_columns
        and function.source_file_path is not None
        and function.entry_point is not None
    )


def sql_functions(functions: Iterable[Any]) -> tuple[Any, ...]:
    """The SQL functions among `functions` whose bodies read no table: the ones run locally."""

    return tuple(
        function
        for function in functions
        if function.language == FunctionLanguage.SQL and reads_no_table(function)
    )


def reads_no_table(function: Any) -> bool:
    """Whether a function's body reads no relation, calling at most other project functions."""

    return all(reference.ref_kind in _FUNCTION_REFERENCES for reference in function.references)


def called_functions(function: Any) -> tuple[str, ...]:
    """The project functions a function's body calls, by name, each once."""

    return tuple(
        dict.fromkeys(
            reference.ref_name
            for reference in function.references
            if reference.ref_kind in _FUNCTION_REFERENCES
        )
    )


def sql_function_keys(functions: Iterable[Any]) -> dict[str, str]:
    """Each locally run SQL function's deployed name, to the name converted SQL calls it by."""

    return {
        str(function.destination.qualified_name): function_name(function)
        for function in sql_functions(functions)
    }


def python_function_sources(functions: Iterable[Any]) -> dict[str, tuple[Path, str]]:
    """Each scalar Python function's file and entry point, by the name converted SQL calls it."""

    return {
        function_name(function): (function.source_file_path, function.entry_point)
        for function in python_functions(functions)
    }


def function_key(*, database: str | None, schema: str | None, name: str) -> str:
    """A function's name as SQLBabel's schema and report give it: its resolved parts, dotted."""

    return ".".join(resolved_name(part) for part in (database, schema, name) if part)


def _function_entry(function: Any) -> dict[str, Any]:
    """A Python function as SQLBabel's schema declares it: its argument and return types."""

    arguments: list[list[str]] = [
        [resolved_name(argument.name), argument.type] for argument in function.arguments
    ]
    return {"language": _PYTHON_LANGUAGE, "arguments": arguments, "returns": function.returns}


def _sql_function_entry(function: Any) -> dict[str, Any]:
    """A SQL function as SQLBabel's schema declares it: its arguments and scalar or table return."""

    arguments: list[list[str]] = [
        [resolved_name(argument.name), argument.type] for argument in function.arguments
    ]
    returns: str | dict[str, list[list[str]]] = (
        {"table": [[resolved_name(column.name), column.type] for column in function.return_columns]}
        if function.return_columns
        else function.returns
    )
    return {"language": _SQL_LANGUAGE, "arguments": arguments, "returns": returns}


def function_name(function: Any) -> str:
    """The name converted SQL calls a project function by: its resolved destination, dotted."""

    destination: Any = function.destination
    return function_key(
        database=destination.database, schema=destination.schema, name=destination.name
    )


def _typed_relation(
    *, parts: tuple[str | None, ...], columns: Iterable[Any]
) -> dict[str, list[_Column]]:
    """One relation by resolved name when every column has a type; NOT NULL only as declared."""

    typed: list[_Column] = []
    for column in columns:
        name: str = resolved_name(column.name)
        column_type: str | None = getattr(column, "type", None)
        if not column_type:
            return {}
        typed.append(
            [name, column_type]
            if getattr(column, "nullable", None) is not False
            else {"name": name, "type": column_type, "declared_not_null": True}
        )
    if not typed:
        return {}
    return {".".join(resolved_name(part) for part in parts if part): typed}


def resolved_name(name: str) -> str:
    """An identifier as Snowflake resolves it: quoted keeps its case, unquoted is upper case."""

    if len(name) > 1 and name.startswith('"') and name.endswith('"'):
        return name[1:-1]
    return name.upper()
