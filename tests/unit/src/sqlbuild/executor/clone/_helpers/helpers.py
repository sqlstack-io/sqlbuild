from __future__ import annotations

import threading
from pathlib import Path
from typing import Any, ClassVar

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledModel,
    CompiledObjectKey,
    CompiledProject,
    CompiledRelationLocation,
    CompiledResourceType,
    CompileModelConfig,
    FunctionPlanEntry,
    MaterializationType,
    ModelPlanEntry,
    PlanAction,
    PlanReason,
    ResolvedTimeTravelRetention,
    TimeTravelRetentionSource,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import RelationInfo
from sqlbuild.compiler.compile.types import (
    CompiledModelView,
    CompiledProjectView,
)


class FakeCloneAdapter(BaseAdapter):
    adapter_name: ClassVar[str] = "clone-test"

    def __init__(
        self,
        *,
        supports_zero_copy: bool,
        origin_is_transient: bool = False,
        origin_names: tuple[str, ...] = ("fact_orders",),
    ) -> None:
        self._supports_zero_copy = supports_zero_copy
        self._origin_is_transient = origin_is_transient
        self._origin_names = origin_names
        self.executed_statements: list[str] = []
        self.used_connections: list[Any] = []

    def supports_zero_copy_clone(self) -> bool:
        return self._supports_zero_copy

    def connect(self, config: dict[str, Any]) -> object:
        del config
        return object()

    def close(self, connection: Any) -> None:
        del connection

    def _execute(self, connection: Any, sql: str) -> None:
        self.used_connections.append(connection)
        self.executed_statements.append(sql)

    def relation_exists(
        self,
        connection: Any,
        *,
        database: str | None,
        schema: str | None,
        name: str,
    ) -> bool:
        del connection, database, schema, name
        return True

    def list_relations(
        self,
        connection: Any,
        *,
        database: str | None,
        schemas: tuple[str, ...] | None,
        names: tuple[str, ...] | None = None,
    ) -> tuple[RelationInfo, ...]:
        self.used_connections.append(connection)
        del database, names
        relations: list[RelationInfo] = []
        for schema in schemas or ():
            for origin_name in self._origin_names:
                relations.append(
                    RelationInfo(
                        database=None,
                        schema=schema,
                        name=origin_name,
                        relation_type="base table",
                        is_transient=self._origin_is_transient,
                    )
                )
        return tuple(relations)

    def render_drop(self, *, destination: str, if_exists: bool = True) -> tuple[str, ...]:
        exists_clause: str = {True: " IF EXISTS", False: ""}[if_exists]
        return (f"DROP TABLE{exists_clause} {destination}",)

    def render_clone(
        self,
        *,
        origin: str,
        destination: str,
        hard_copy: bool = False,
        origin_is_transient: bool = False,
    ) -> tuple[str, ...]:
        table_kind: str = {True: "TRANSIENT TABLE", False: "TABLE"}[origin_is_transient]
        statements: dict[bool, str] = {
            True: f"CREATE OR REPLACE TABLE {destination} AS SELECT * FROM {origin}",
            False: f"CREATE {table_kind} {destination} CLONE {origin}",
        }
        return (statements[hard_copy],)

    def render_create_function(self, **kwargs: Any) -> tuple[str, ...]:
        return (f"CREATE FUNCTION {kwargs['destination']}",)


def _no_wait() -> None:
    return None


class GatedCloneAdapter(FakeCloneAdapter):
    """Holds table clones until `parties` run, plus a grace period, and records events and peak.

    It refuses the `refused_connection`th connection it opens.
    """

    def __init__(
        self, *, origin_names: tuple[str, ...], parties: int, refused_connection: int = 0
    ) -> None:
        super().__init__(supports_zero_copy=True, origin_names=origin_names)
        self._parties: int = parties
        self._refused_connection: int = refused_connection
        self._released: threading.Event = threading.Event()
        self._lock: threading.Lock = threading.Lock()
        self._clones: int = 0
        self.peak: int = 0
        self.opened: int = 0
        self.events: list[tuple[str, str]] = []

    def connect(self, config: dict[str, Any]) -> object:
        del config
        with self._lock:
            self.opened += 1
            refused: bool = self.opened == self._refused_connection
        {True: self._refuse, False: _no_wait}[refused]()
        return object()

    def _refuse(self) -> None:
        raise ConnectionError(f"connection {self._refused_connection} refused")

    def _execute(self, connection: Any, sql: str) -> None:
        with self._lock:
            self.used_connections.append(connection)
            self.executed_statements.append(sql)
            self.events.append(("start", sql))
        {True: self._hold, False: _no_wait}[" CLONE " in sql]()
        with self._lock:
            self.events.append(("end", sql))

    def _hold(self) -> None:
        with self._lock:
            self._clones += 1
            self.peak = max(self.peak, self._clones)
            reached: bool = self._clones >= self._parties
        {True: self._release_soon, False: _no_wait}[reached]()
        _ = self._released.wait(timeout=10)
        with self._lock:
            self._clones -= 1

    def _release_soon(self) -> None:
        threading.Timer(0.3, self._released.set).start()


def event_positions(events: list[tuple[str, str]]) -> dict[tuple[str, str], int]:
    """Where each start or end of a statement falls among the recorded events."""
    return {event: index for index, event in enumerate(events)}


def build_clone_source_entry(*, schema: str, name: str) -> CloneSourcePlanEntry:
    return CloneSourcePlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.SOURCE, name=name),
        name=name,
        destination=CompiledRelationLocation(
            database=None,
            schema=schema,
            name=name,
            qualified_name=f"{schema}.{name}",
        ),
    )


def build_clone_model_entry(*, schema: str, name: str) -> ModelPlanEntry:
    return ModelPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name=name),
        name=name,
        relative_path=Path("models") / f"{name}.sql",
        materialization_type=MaterializationType.TABLE,
        action=PlanAction.CREATE_TABLE,
        reason=PlanReason.FIRST_RUN,
        destination=CompiledRelationLocation(
            database=None,
            schema=schema,
            name=name,
            qualified_name=f"{schema}.{name}",
        ),
        fingerprint_query_sql="SELECT 1",
        resolved_sql="SELECT 1",
        logical_ddl="MODEL (description 'Test model.', materialized table);",
    )


def build_clone_function_entry(
    *, schema: str, name: str, fingerprint_schema: str | None = None
) -> FunctionPlanEntry:
    destination: CompiledRelationLocation = CompiledRelationLocation(
        database=None,
        schema=schema,
        name=name,
        qualified_name=f"{schema}.{name}",
    )
    return FunctionPlanEntry(
        key=CompiledObjectKey(resource_type=CompiledResourceType.UDF, name=name),
        name=name,
        relative_path=Path("sql/functions/sql") / f"{name}.sql",
        destination=destination,
        arguments=(),
        returns="INTEGER",
        body_sql="1",
        fingerprint_query_sql="body=1",
        fingerprint_destination=CompiledRelationLocation(
            database=None,
            schema=fingerprint_schema or schema,
            name=name,
            qualified_name=f"{fingerprint_schema or schema}.{name}",
        ),
    )


def build_clone_retention_project() -> CompiledProjectView:
    return CompiledProject(
        run_id="clone-retention-run",
        effective_target_name="test",
        effective_connection={},
        effective_vars={},
        models=(
            _build_retention_model(name="orders", schema="analytics"),
            _build_retention_model(name="customers", schema="customer_mart"),
        ),
    )


def _build_retention_model(*, name: str, schema: str) -> CompiledModelView:
    key: CompiledObjectKey = CompiledObjectKey(
        resource_type=CompiledResourceType.MODEL,
        name=name,
    )
    return CompiledModel(
        key=key,
        deps=(),
        name=name,
        relative_path=Path(f"sql/models/{name}.sql"),
        query_sql=f"SELECT 1 AS {name}_id",
        config=CompileModelConfig(
            time_travel_retention=ResolvedTimeTravelRetention(
                desired_days=7,
                unmanaged=False,
                source=TimeTravelRetentionSource.MODEL,
            )
        ),
        destination=CompiledRelationLocation(
            database="warehouse",
            schema=schema,
            name=name,
            qualified_name=f"warehouse.{schema}.{name}",
        ),
    )
