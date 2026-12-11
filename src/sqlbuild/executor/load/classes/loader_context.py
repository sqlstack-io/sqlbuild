"""What every `@loader` receives as `ctx`: SQLLoad's table context with SQLBuild's run."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import Any

from sqlload_api import Connection, Context, Http, http

from sqlbuild._native import TargetSettings
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.node_logger import NodeLogger
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load.models import (
    LoaderRelationRef,
    LoaderResult,
    LoaderRunState,
    LoaderSkipResult,
)
from sqlbuild.executor.node_results.models import NodeResultEnvelope
from sqlbuild.executor.python_nodes.constants import MISSING_DEFAULT
from sqlbuild.provider.main.runtime import ProviderContainer


class LoaderContext(Context):
    """Every `@loader`'s `ctx`: SQLLoad's table context and cursor window, and SQLBuild's run."""

    def __init__(
        self, *, sqlbuild: LoaderRunState, connection_name: str | None = None, **context: Any
    ) -> None:
        self._sqlbuild: LoaderRunState = sqlbuild
        self._connection_name: str | None = connection_name
        super().__init__(**context)

    def http(self, *, headers: dict[str, str] | None = None) -> Http:
        """`sl.http` requests to the loader's connection; SQLLoad runs the jobs it returns."""

        if self._connection_name is None:
            raise ExecutorInputError(
                "ctx.http() needs @loader(connection=...) naming an http connection, and a "
                "write_strategy, so that SQLLoad runs the job the loader returns"
            )
        return http(connection=self._connection_name, headers=headers)

    @property
    def source(self) -> Callable[[str], LoaderRelationRef]:
        """`ctx.source(name)`: a reference to the project source `name`."""

        return self._sqlbuild.source

    @source.setter
    def source(self, value: str) -> None:
        self.source_name: str = value

    @property
    def connection(self) -> Any:
        """The live warehouse connection."""

        return self._sqlbuild.connection

    @property
    def source_connection(self) -> Connection:
        """The source connection the loader names (empty without one); call it for another."""

        return self._connection

    @property
    def adapter(self) -> BaseAdapter:
        """The warehouse adapter."""

        return self._sqlbuild.adapter

    @property
    def connection_config(self) -> dict[str, object]:
        """The warehouse connection's settings."""

        return self._sqlbuild.connection_config

    @property
    def destination(self) -> str:
        """The qualified relation the loader fills."""

        return self._sqlbuild.destination

    @property
    def destination_database(self) -> str | None:
        """The destination's database, or `None` for the target's."""

        return self._sqlbuild.destination_database

    @property
    def destination_schema(self) -> str | None:
        """The destination's schema, or `None` for the target's."""

        return self._sqlbuild.destination_schema

    @property
    def destination_name(self) -> str:
        """The destination's unqualified name."""

        return self._sqlbuild.destination_name

    @property
    def run_id(self) -> str:
        """The run's identifier."""

        return self._sqlbuild.run_id

    @property
    def target(self) -> str | None:
        """The target's name."""

        return self._sqlbuild.target

    @property
    def target_config(self) -> TargetSettings | None:
        """The target's settings."""

        return self._sqlbuild.target_config

    @property
    def vars(self) -> dict[str, object]:
        """The project's variables for this run."""

        return self._sqlbuild.vars

    @property
    def use_color(self) -> bool:
        """Whether output is coloured."""

        return self._sqlbuild.use_color

    @property
    def providers(self) -> ProviderContainer:
        """The project's providers, by name."""

        return self._sqlbuild.providers

    @property
    def result_store(self) -> Any | None:
        """Where upstream node results are stored, if anywhere."""

        return self._sqlbuild.result_store

    @property
    def runtime_dir(self) -> Path:
        """The run's working directory."""

        return self._sqlbuild.runtime_dir

    @property
    def log(self) -> NodeLogger:
        """`ctx.log.info(...)`, `.warning(...)` or `.error(...)`, kept with the run's events."""

        return self._sqlbuild.log

    def execute_sql(self, sql: str) -> Any:
        """Run `sql` on the warehouse, recorded with the run."""

        return self._sqlbuild.execute_sql(sql)

    def query(self, sql: str) -> Any:
        """Run `sql` on the warehouse and return what it returns, recorded with the run."""

        return self._sqlbuild.query(sql)

    def progress(self, message: str) -> None:
        """Report progress of a long load."""

        self._sqlbuild.progress(message)

    def skip(self, *, reason: str, mode: SkipMode = SkipMode.SOFT) -> LoaderSkipResult:
        """Return a skip signal for the current source loader."""

        return self._sqlbuild.skip(reason=reason, mode=mode)

    def result(
        self,
        *,
        payload: object | None = None,
        metadata: dict[str, object] | None = None,
        materialized: bool | None = None,
    ) -> LoaderResult:
        """Return a successful result for a self-managed source loader."""

        return self._sqlbuild.result(payload=payload, metadata=metadata, materialized=materialized)

    def qualify_name(
        self, *, name: str, database: str | None = None, schema: str | None = None
    ) -> str:
        """Return a fully-qualified relation name, preserving already-qualified input."""

        return self._sqlbuild.qualify_name(name=name, database=database, schema=schema)

    def qualify_in_destination_schema(self, name: str) -> str:
        """Return a relation name qualified into the destination database/schema."""

        return self._sqlbuild.qualify_in_destination_schema(name)

    def loader(self, loader_fn: Callable[..., object]) -> LoaderRelationRef:
        """Return a relation reference for an upstream loader function."""

        return self._sqlbuild.loader(loader_fn)

    def result_of(
        self,
        *,
        node_function: Callable[..., object],
        run_id: str | None = None,
        default: object = MISSING_DEFAULT,
    ) -> NodeResultEnvelope | object:
        """Return the latest persisted upstream result by Python node function reference."""

        return self._sqlbuild.result_of(node_function=node_function, run_id=run_id, default=default)

    def results_of(
        self, *, node_function: Callable[..., object], limit: int
    ) -> tuple[NodeResultEnvelope, ...]:
        """Return persisted successful upstream result history, newest first."""

        return self._sqlbuild.results_of(node_function=node_function, limit=limit)
