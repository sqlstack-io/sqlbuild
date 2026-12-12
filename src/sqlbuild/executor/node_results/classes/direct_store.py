"""Direct-mode runtime node result store."""

from __future__ import annotations

from contextlib import AbstractContextManager, nullcontext
from dataclasses import replace
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.node_results.classes.node_result_store import NodeResultStore
from sqlbuild.executor.node_results.main._read import read_node_results
from sqlbuild.executor.node_results.main._write import write_node_result_record
from sqlbuild.executor.node_results.models import (
    NodeResultEnvelope,
    NodeResultQuery,
    NodeResultRecord,
)


class DirectNodeResultStore(NodeResultStore):
    """Warehouse-backed node result store for direct-mode execution."""

    def __init__(
        self,
        *,
        adapter: BaseAdapter,
        connection: Any,
        database: str | None,
        schema: str | None,
        previous_locations: tuple[tuple[str | None, str | None], ...] = (),
        fallback_locations: tuple[tuple[str | None, str | None], ...] = (),
        write_lock: AbstractContextManager[Any] | None = None,
    ) -> None:
        self.adapter: BaseAdapter = adapter
        self.connection: Any = connection
        self.previous_locations: tuple[tuple[str | None, str | None], ...] = previous_locations
        self.fallback_locations: tuple[tuple[str | None, str | None], ...] = fallback_locations
        self.write_lock: AbstractContextManager[Any] = (
            nullcontext() if write_lock is None else write_lock
        )
        self._schema_ready: bool = False
        super().__init__(database=database, schema=schema)

    def _prepare_schema(self, *, schema: str) -> None:
        """Create the schema, or accept one that exists where this role may not create schemas."""

        try:
            self.adapter.ensure_schema(
                connection=self.connection,
                database=self.database,
                schema=schema,
                statement_recorder=StatementRecorder(),
            )
        except Exception:
            if not self.adapter.schema_exists(
                connection=self.connection, database=self.database, schema=schema
            ):
                raise
        self._schema_ready = True

    def write(self, record: NodeResultRecord) -> None:
        if self.schema is None:
            return
        with self.write_lock:
            if not self._schema_ready:
                self._prepare_schema(schema=self.schema)
            write_node_result_record(
                connection=self.connection,
                execute=self.adapter.execute,
                database=self.database,
                schema=self.schema,
                record=record,
                render_qualified_name=self.adapter.render_qualified_name,
                render_framework_type=self.adapter.render_framework_type,
                render_create_table_sql=self.adapter.render_create_node_result_table_sql,
                render_create_index_sqls=self.adapter.render_create_node_result_index_sqls,
            )
        self._cache_record(record=record)

    def _read_persisted(self, *, query: NodeResultQuery) -> tuple[NodeResultEnvelope, ...]:
        """Newest rows of this store and `previous_locations`, else the first fallback with rows."""

        results: list[NodeResultEnvelope] = list(
            self._read_at(database=self.database, schema=self.schema, query=query)
        )
        location: tuple[str | None, str | None]
        for location in self.previous_locations:
            results.extend(self._read_moved(location=location, query=query))
        results.sort(key=lambda envelope: envelope.ts, reverse=True)
        for location in self.fallback_locations:
            if results:
                break
            results = list(self._read_moved(location=location, query=query))
        return tuple(results[: query.limit])

    def _read_moved(
        self, *, location: tuple[str | None, str | None], query: NodeResultQuery
    ) -> tuple[NodeResultEnvelope, ...]:
        database, schema = location
        return self._read_at(
            database=database,
            schema=schema,
            query=replace(query, target_database=database, target_schema=schema),
        )

    def _read_at(
        self, *, database: str | None, schema: str | None, query: NodeResultQuery
    ) -> tuple[NodeResultEnvelope, ...]:
        if schema is None:
            return ()
        return read_node_results(
            connection=self.connection,
            execute=self.adapter.execute,
            relation_exists=self.adapter.relation_exists,
            database=database,
            schema=schema,
            query=query,
            render_qualified_name=self.adapter.render_qualified_name,
        )
