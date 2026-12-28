"""The scalar Python functions a local DuckDB run declares, refuses and registers."""

from __future__ import annotations

from collections.abc import Iterable
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.local._helpers.decisions import python_function_mismatch
from sqlbuild.executor.local._helpers.schema import (
    python_function_schema,
    python_function_sources,
    python_functions,
)
from sqlbuild.executor.local.classes.local_test_adapter import LocalTestAdapter
from sqlbuild.executor.local.models import LocalPythonFunctions


def local_python_functions(
    *, functions: Iterable[Any], adapter: BaseAdapter
) -> LocalPythonFunctions:
    """The scalar Python functions among `functions`, as a local run over `adapter` uses them."""

    found: tuple[Any, ...] = python_functions(functions)
    return LocalPythonFunctions(
        schema=python_function_schema(found),
        mismatches={
            function.name: reason
            for function in found
            if (reason := python_function_mismatch(function)) is not None
        },
        register=LocalTestAdapter(
            project_adapter=adapter,
            schema=None,
            time_zone=None,
            function_sources=python_function_sources(found),
            sql_function_keys={},
        ).register_functions,
    )
