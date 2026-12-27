"""A run-scoped in-memory DuckDB that runs a project's unit test SQL, converted by SQLBabel."""

from __future__ import annotations

import threading
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

import sqlbabel
from dagnet.runtime.observability.constants import LOCAL_RUN_ON

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import FunctionDefinition, TemporaryFunction
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.compiler.compile.types import FunctionLanguage
from sqlbuild.errors.contracts.exceptions import ExecutorInputError, LocalRunRefusedError
from sqlbuild.executor.local._helpers.conversion import converted, converted_function
from sqlbuild.executor.local._helpers.runtime import local_run_refusal
from sqlbuild.executor.local.constants import (
    CANNOT_RUN_LOCALLY_CODE,
    CANNOT_RUN_LOCALLY_HELP,
    CONVERTED_DIALECT,
    FUNCTION_REASON_CATEGORY,
    LOCAL_SESSION_SQL,
    SQLBABEL_FUNCTION_CATEGORY,
    SQLBABEL_PREFIX,
)
from sqlbuild.executor.local.models import ConvertedFunctionSql, ConvertedSql
from sqlbuild.runtime.observability.classes.statement_lifecycle import StatementLifecycle

_INVALIDATED_MARKER: str = "database has been invalidated"
_FATAL_ERRORS: frozenset[str] = frozenset({"FatalException", "InternalException"})


class LocalTestAdapter(DuckDbAdapter):
    """Renders test SQL as the project's adapter does and runs it in DuckDB after conversion."""

    def __init__(
        self,
        *,
        project_adapter: BaseAdapter,
        schema: Mapping[str, Any] | None,
        time_zone: str | None,
        function_sources: Mapping[str, tuple[Path, str]],
        sql_function_keys: Mapping[str, str],
    ) -> None:
        super().__init__()
        self._project_adapter: BaseAdapter = project_adapter
        self._dialect: str | None = project_adapter.sql_analysis_dialect()
        self._schema: Mapping[str, Any] | None = schema
        self._time_zone: str | None = time_zone
        self._macros_lock: threading.Lock = threading.Lock()
        self._macros: dict[int, set[str]] = {}
        self._function_sources: Mapping[str, tuple[Path, str]] = function_sources
        self._sql_function_keys: Mapping[str, str] = sql_function_keys
        self._function_statements: dict[str, None] = {}
        self._handlers: dict[str, Callable[..., Any]] = {}
        self._functions: dict[int, set[str]] = {}

    def sql_analysis_dialect(self) -> str | None:
        return self._dialect

    def render_set_difference_operator(self) -> str:
        return self._project_adapter.render_set_difference_operator()

    def render_create_temporary_function(
        self, *, name: str, definition: FunctionDefinition
    ) -> TemporaryFunction | None:
        """A Python function needs no copy; a SQL one's is its converted body's DuckDB macro."""

        if self._dialect != CONVERTED_DIALECT:
            return super().render_create_temporary_function(name=name, definition=definition)
        if definition.language == FunctionLanguage.PYTHON:
            return TemporaryFunction(target=definition.destination, statements=())
        key: str | None = self._sql_function_keys.get(definition.destination)
        if key is None:
            return None
        function: ConvertedFunctionSql = converted_function(
            name=key, body=definition.body_sql, schema=self._schema or {}, time_zone=self._time_zone
        )
        if not function.statements:
            return None
        with self._macros_lock:
            self._function_statements.update(dict.fromkeys(function.statements))
        return TemporaryFunction(target=definition.destination, statements=function.statements)

    def create_sql_test_output(self, *, connection: Any, sql: str, name: str) -> str | None:
        """Compare inline: each comparison converts as one statement."""

        del connection, sql, name
        return None

    def connect(self, config: dict[str, Any]) -> Any:
        connection: Any = super().connect(config)
        with StatementLifecycle.run_on_scope(LOCAL_RUN_ON):
            for sql in LOCAL_SESSION_SQL:
                _ = super().execute(connection=connection, sql=sql)
        return connection

    def execute(self, *, connection: Any, sql: str) -> Any:
        try:
            with StatementLifecycle.run_on_scope(LOCAL_RUN_ON):
                return self._converted_execute(connection=connection, sql=sql)
        except Exception as error:
            fatal: bool = _INVALIDATED_MARKER in str(error) or type(error).__name__ in _FATAL_ERRORS
            if fatal:
                self._reopen(connection)
            refused: LocalRunRefusedError | None = (
                local_run_refusal(error=error, fatal=fatal)
                if self._dialect == CONVERTED_DIALECT
                else None
            )
            if refused is not None:
                raise refused from error
            raise

    def _reopen(self, connection: Any) -> None:
        """Replace a run-scoped database DuckDB invalidated, so later tests get a working one."""

        import duckdb

        object.__setattr__(connection, "raw_connection", duckdb.connect(database=":memory:"))
        with self._macros_lock:
            self._macros.pop(id(connection), None)
            self._functions.pop(id(connection), None)
            functions: tuple[str, ...] = tuple(self._function_statements)
        with StatementLifecycle.run_on_scope(LOCAL_RUN_ON):
            for sql in (*LOCAL_SESSION_SQL, *functions):
                _ = super().execute(connection=connection, sql=sql)

    def _converted_execute(self, *, connection: Any, sql: str) -> Any:
        with self._macros_lock:
            converted_already: bool = sql in self._function_statements
        if self._dialect != CONVERTED_DIALECT or sql in LOCAL_SESSION_SQL or converted_already:
            return super().execute(connection=connection, sql=sql)
        conversion: ConvertedSql = converted(
            sql=sql, schema=self._schema, time_zone=self._time_zone, path="test.sql"
        )
        if not conversion.converted:
            raise ExecutorInputError(
                "SQLBabel refused SQL the local test run needed: "
                + "; ".join(
                    f"{refusal.get('code') or refusal.get('category')}: "
                    f"{refusal.get('label') or refusal.get('construct')}"
                    for refusal in conversion.refusals
                ),
                code=CANNOT_RUN_LOCALLY_CODE,
                help=CANNOT_RUN_LOCALLY_HELP,
            )
        self._install_macros(connection=connection, macros=conversion.macros)
        self.register_functions(connection=connection, functions=conversion.python_functions)
        return super().execute(connection=connection, sql=conversion.sql)

    def _install_macros(self, *, connection: Any, macros: tuple[str, ...]) -> None:
        """Run the helper macros converted SQL calls, once per connection."""

        with self._macros_lock:
            installed: set[str] = self._macros.setdefault(id(connection), set())
            missing: list[str] = [macro for macro in macros if macro not in installed]
            installed.update(missing)
        for macro in missing:
            _ = super().execute(connection=connection, sql=macro)

    def register_functions(
        self, *, connection: Any, functions: tuple[Mapping[str, Any], ...]
    ) -> None:
        """Register the project Python functions converted SQL calls, once per connection."""

        with self._macros_lock:
            registered: set[str] = self._functions.setdefault(id(connection), set())
            missing: list[Mapping[str, Any]] = [
                function for function in functions if function["name"] not in registered
            ]
        if missing:
            connection.complete()
        for function in missing:
            name: str = function["name"]
            project: bool = name in self._function_sources
            handlers: dict[str, Callable[..., Any]] = {name: self._handler(name)} if project else {}
            category, construct = (
                (FUNCTION_REASON_CATEGORY, name)
                if project
                else (SQLBABEL_FUNCTION_CATEGORY, name.removeprefix(SQLBABEL_PREFIX))
            )
            try:
                sqlbabel.register_functions(
                    connection=connection.raw_connection,
                    functions=[function],
                    handlers=handlers,
                )
            except Exception as error:
                raise LocalRunRefusedError(
                    f"the test calls {category} {construct}, which DuckDB could not register "
                    f"where the tests run: {type(error).__name__}: {error}",
                    category=category,
                    construct=construct,
                    help=CANNOT_RUN_LOCALLY_HELP,
                ) from error
            with self._macros_lock:
                registered.add(name)

    def _handler(self, name: str) -> Callable[..., Any]:
        """The project function `name` resolves to, imported from its file once per run."""

        with self._macros_lock:
            handler: Callable[..., Any] | None = self._handlers.get(name)
        if handler is not None:
            return handler
        source_file_path, entry_point = self._function_sources[name]
        try:
            handler = self._load_python_udf_callable(
                source_file_path=source_file_path, entry_point=entry_point
            )
        except Exception as error:
            raise LocalRunRefusedError(
                f"the test calls project function {name}, whose Python code does not load "
                f"where the tests run: {type(error).__name__}: {error}",
                category=FUNCTION_REASON_CATEGORY,
                construct=name,
                help=CANNOT_RUN_LOCALLY_HELP,
            ) from error
        with self._macros_lock:
            return self._handlers.setdefault(name, handler)
