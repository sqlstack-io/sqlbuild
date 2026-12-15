"""The project's declared relations, column types and Python functions, for SQLBabel's schema."""

from __future__ import annotations

from collections.abc import Iterable
from pathlib import Path
from typing import Any

from sqlbuild.compiler.compile.types import FunctionLanguage

_PYTHON_LANGUAGE: str = "python"

type _Column = list[str] | dict[str, str | bool]


def project_schema(project: Any) -> dict[str, Any]:
    """Sources, seeds, models with typed columns, and scalar Python functions, by resolved name."""

    relations: dict[str, list[_Column]] = {}
    for source in getattr(project, "sources", ()):
        entry: Any = source.source_entry
        relations.update(
            _typed_relation(
                parts=(entry.database, entry.schema, entry.table or entry.name),
                columns=(
                    (column.name, getattr(column, "type", None), getattr(column, "nullable", None))
                    for column in entry.columns
                ),
            )
        )
    for seed in getattr(project, "seeds", ()):
        destination: Any = seed.destination
        relations.update(
            _typed_relation(
                parts=(destination.database, destination.schema, destination.name),
                columns=(
                    (column.name, column.type, column.nullable)
                    for column in seed.schema_entry.columns
                ),
            )
        )
    for model in getattr(project, "models", ()):
        schema_entry: Any = model.schema_entry
        if schema_entry is None:
            continue
        destination = model.destination
        relations.update(
            _typed_relation(
                parts=(destination.database, destination.schema, destination.name),
                columns=(
                    (column.name, column.type, column.nullable) for column in schema_entry.columns
                ),
            )
        )
    return {
        "relations": relations,
        "functions": python_function_schema(python_functions(getattr(project, "functions", ()))),
    }


def python_function_schema(functions: Iterable[Any]) -> dict[str, dict[str, Any]]:
    """Python functions as SQLBabel's schema declares them, by the name converted SQL calls."""

    return {_function_name(function): _function_entry(function) for function in functions}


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


def python_function_sources(functions: Iterable[Any]) -> dict[str, tuple[Path, str]]:
    """Each scalar Python function's file and entry point, by the name converted SQL calls it."""

    return {
        _function_name(function): (function.source_file_path, function.entry_point)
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


def _function_name(function: Any) -> str:
    destination: Any = function.destination
    return function_key(
        database=destination.database, schema=destination.schema, name=destination.name
    )


def _typed_relation(
    *, parts: tuple[str | None, ...], columns: Iterable[tuple[str, str | None, bool | None]]
) -> dict[str, list[_Column]]:
    """One relation keyed by its resolved name when every column has a declared type, else none.

    A column declared NOT NULL says so as a declaration only: nothing checked the rows a local
    test reads, so SQLBabel still refuses a NOT IN over it unless `not_in_nullable` is allowed.
    """

    typed: list[_Column] = []
    for name, column_type, nullable in columns:
        if not column_type:
            return {}
        typed.append(
            [resolved_name(name), column_type]
            if nullable is not False
            else {"name": resolved_name(name), "type": column_type, "declared_not_null": True}
        )
    if not typed:
        return {}
    return {".".join(resolved_name(part) for part in parts if part): typed}


def resolved_name(name: str) -> str:
    """An identifier as Snowflake resolves it: quoted keeps its case, unquoted is upper case."""

    if len(name) > 1 and name.startswith('"') and name.endswith('"'):
        return name[1:-1]
    return name.upper()
