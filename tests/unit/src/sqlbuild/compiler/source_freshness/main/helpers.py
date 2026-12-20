from __future__ import annotations

from collections.abc import Callable
from datetime import UTC, datetime
from types import MappingProxyType
from typing import Any

from sqlbuild._native import (
    SOURCE_FRESHNESS_TABLE_NAME,
    CompiledObjectKey,
    CompiledProject,
    CompiledResourceType,
    Dialect,
    DirectSourceFreshnessPlanningResult,
    PlannerRelationsContext,
    PlannerScope,
    SourceEntry,
    SourceFreshnessAgePolicy,
    SourceFreshnessConfig,
    SourceFreshnessIdentity,
    SourceFreshnessRecord,
    SourceFreshnessRenderers,
    SourceFreshnessStrategy,
    SourceFreshnessValueKind,
    build_planner_source_freshness_result,
    build_source_freshness_read_latest_sql,
    live_reads,
    source_freshness_data_version_hash,
    write_source_freshness_records,
)
from sqlbuild.adapter.contract.models import (
    RelationLookup,
    TableFreshnessMetadata,
    TableFreshnessRequest,
)
from sqlbuild.adapter.contract.types import FrameworkType
from sqlbuild.adapter.relations.main.relation_lookup import build_relation_lookup
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.unit.src.sqlbuild.compiler.planner._helpers.helpers import (
    build_selection_model,
    model_key,
)
from tests.unit.src.sqlbuild.compiler.source_freshness.main._test_types import (
    DirectSourceFreshnessPropagationTestCase,
)


def state_table_exists_map(
    *,
    adapter: Any,
    connection: Any,
    state_database: str | None,
    state_schemas: tuple[str, ...],
) -> dict[str, bool]:
    """Build the freshness state-table existence map the planning entrypoint requires."""

    lookup: RelationLookup = build_relation_lookup(
        adapter=adapter,
        connection=connection,
        locations=tuple(
            (state_database, schema, SOURCE_FRESHNESS_TABLE_NAME) for schema in state_schemas
        ),
    )
    return {
        schema: lookup.exists(schema=schema, name=SOURCE_FRESHNESS_TABLE_NAME)
        for schema in state_schemas
    }


class FakeSourceFreshnessExecute:
    def __init__(self, *, rows: list[tuple[Any, ...]]) -> None:
        self._rows: list[tuple[Any, ...]] = rows
        self.executed_sql: list[str] = []

    def __call__(self, *, connection: object, sql: str) -> Any:
        del connection
        self.executed_sql.append(sql)
        return _FakeResult(self._rows)


class FailingSourceFreshnessExecute(FakeSourceFreshnessExecute):
    def __init__(self, *, read_error: Exception) -> None:
        super().__init__(rows=[])
        self._read_error = read_error

    def __call__(self, *, connection: object, sql: str) -> Any:
        del connection
        self.executed_sql.append(sql)
        raise self._read_error


class FakeSourceFreshnessWriteExecute:
    def __init__(self) -> None:
        self.executed_sql: list[str] = []

    def __call__(self, *, connection: Any, sql: str) -> None:
        del connection
        self.executed_sql.append(sql)


class _FakeResult:
    def __init__(self, rows: list[tuple[Any, ...]]) -> None:
        self._rows: list[tuple[Any, ...]] = rows

    def fetchall(self) -> list[tuple[Any, ...]]:
        return self._rows


def render_qualified_name(*, database: str | None, schema: str | None, name: str) -> str | None:
    names_by_parts: dict[tuple[bool, bool], str | None] = {
        (True, False): None,
        (True, True): None,
        (False, True): f"{database}.{schema}.{name}",
        (False, False): f"{schema}.{name}",
    }
    return names_by_parts[(schema is None, database is not None)]


def render_read_latest_sql(*, database: str | None, schema: str) -> str:
    return build_source_freshness_read_latest_sql(
        database=database,
        schema=schema,
        render_qualified_name=render_qualified_name,
    )


def render_sentinel_read_latest_sql(*, database: str | None, schema: str) -> str:
    del database, schema
    return "SELECT 'sentinel latest source freshness sql'"


def render_create_source_freshness_index_sqls(
    *, database: str | None, schema: str
) -> tuple[str, ...]:
    del database, schema
    return ("CREATE INDEX sentinel_source_freshness_idx",)


def write_optional_previous_record(
    *,
    adapter: DuckDbAdapter,
    connection: Any,
    render_qualified_name: Callable[..., str | None],
    render_framework_type: Callable[[FrameworkType], str],
    data_version: str | None,
) -> None:
    previous_record: SourceFreshnessRecord = SourceFreshnessRecord(
        source_name="raw.orders",
        target_database=None,
        target_schema=None,
        target_name=None,
        run_id="previous",
        strategy=SourceFreshnessStrategy.SQL.value,
        value_kind=SourceFreshnessValueKind.INTEGER.value,
        data_version=data_version or "",
        data_version_hash=source_freshness_data_version_hash(
            source_name="raw.orders",
            strategy=SourceFreshnessStrategy.SQL,
            value_kind=SourceFreshnessValueKind.INTEGER,
            data_version=data_version or "",
        ),
        observed_at=datetime(2026, 1, 15, 10, 0, 0, tzinfo=UTC),
    )
    _OPTIONAL_PREVIOUS_RECORD_WRITERS[data_version is not None](
        adapter,
        connection,
        render_qualified_name,
        render_framework_type,
        previous_record,
    )


def _write_previous_record(
    adapter: DuckDbAdapter,
    connection: Any,
    render_qualified_name: Callable[..., str | None],
    render_framework_type: Callable[[FrameworkType], str],
    previous_record: SourceFreshnessRecord,
) -> None:
    write_source_freshness_records(
        connection=connection,
        execute=adapter.execute,
        database=None,
        schema="state_schema",
        records=(previous_record,),
        renderers=SourceFreshnessRenderers(
            render_qualified_name=render_qualified_name,
            render_framework_type=render_framework_type,
            render_insert_records_sql=adapter.render_insert_source_freshness_records_sql,
        ),
    )


def _skip_previous_record(
    adapter: DuckDbAdapter,
    connection: Any,
    render_qualified_name: Callable[..., str | None],
    render_framework_type: Callable[[FrameworkType], str],
    previous_record: SourceFreshnessRecord,
) -> None:
    del adapter, connection, render_qualified_name, render_framework_type, previous_record


_OPTIONAL_PREVIOUS_RECORD_WRITERS: MappingProxyType[
    bool,
    Callable[
        [
            DuckDbAdapter,
            Any,
            Callable[..., str | None],
            Callable[[FrameworkType], str],
            SourceFreshnessRecord,
        ],
        None,
    ],
] = MappingProxyType({False: _skip_previous_record, True: _write_previous_record})


def write_previous_record_to_schema(
    *,
    adapter: DuckDbAdapter,
    connection: Any,
    render_qualified_name: Callable[..., str | None],
    render_framework_type: Callable[[FrameworkType], str],
    schema: str,
    source_name: str,
    data_version: str,
    observed_at: datetime = datetime(2026, 1, 15, 10, 0, 0, tzinfo=UTC),
) -> None:
    write_source_freshness_records(
        connection=connection,
        execute=adapter.execute,
        database=None,
        schema=schema,
        records=(
            SourceFreshnessRecord(
                source_name=source_name,
                target_database=None,
                target_schema=None,
                target_name=None,
                run_id="previous",
                strategy=SourceFreshnessStrategy.SQL.value,
                value_kind=SourceFreshnessValueKind.INTEGER.value,
                data_version=data_version,
                data_version_hash=source_freshness_data_version_hash(
                    source_name=source_name,
                    strategy=SourceFreshnessStrategy.SQL,
                    value_kind=SourceFreshnessValueKind.INTEGER,
                    data_version=data_version,
                ),
                observed_at=observed_at,
            ),
        ),
        renderers=SourceFreshnessRenderers(
            render_qualified_name=render_qualified_name,
            render_framework_type=render_framework_type,
            render_insert_records_sql=adapter.render_insert_source_freshness_records_sql,
        ),
    )


def timestamp_source_freshness_record(
    *, data_version: str, data_version_hash: str
) -> SourceFreshnessRecord:
    """Build one timestamp record for state compatibility tests."""

    return SourceFreshnessRecord(
        source_name="raw.orders",
        target_database=None,
        target_schema="raw",
        target_name="orders",
        run_id="run_001",
        strategy="column",
        value_kind="timestamp",
        data_version=data_version,
        data_version_hash=data_version_hash,
        observed_at=datetime(2026, 1, 15, 12, 5, tzinfo=UTC),
    )


def source_freshness_identity(source_name: str) -> SourceFreshnessIdentity:
    return SourceFreshnessIdentity(
        source_name=source_name,
        target_database=None,
        target_schema=None,
        target_name=None,
    )


def downstream_deps_from_edges(
    edges: dict[str, tuple[str, ...]],
) -> dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]]:
    downstream_deps: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = {}
    for raw_key, downstream in edges.items():
        compiled_downstream: list[CompiledObjectKey] = []
        for raw_downstream in downstream:
            compiled_downstream.append(compiled_key(raw_downstream))
        downstream_deps[compiled_key(raw_key)] = tuple(compiled_downstream)
    return downstream_deps


def compiled_key(raw: str) -> CompiledObjectKey:
    raw_type: str
    name: str
    raw_type, name = raw.split(":", 1)
    return CompiledObjectKey(resource_type=CompiledResourceType(raw_type), name=name)


class PerTableFreshnessDuckDbAdapter(DuckDbAdapter):
    """DuckDB adapter double returning configured per-table freshness outcomes."""

    def __init__(self, *, outcomes: dict[str, TableFreshnessMetadata]) -> None:
        super().__init__()
        self.outcomes: dict[str, TableFreshnessMetadata] = outcomes
        self.batch_requests: list[tuple[TableFreshnessRequest, ...]] = []

    def supports_table_freshness_metadata(self) -> bool:
        return True

    def get_tables_freshness_metadata(
        self,
        *,
        connection: Any,
        requests: tuple[TableFreshnessRequest, ...],
    ) -> dict[TableFreshnessRequest, TableFreshnessMetadata]:
        del connection
        self.batch_requests.append(requests)
        requests_by_name: dict[str, TableFreshnessRequest] = {
            request.name: request for request in requests
        }
        return {requests_by_name[name]: metadata for name, metadata in self.outcomes.items()}


def observed_table_freshness(version: int) -> TableFreshnessMetadata:
    """Return an observed integer table freshness outcome."""

    return TableFreshnessMetadata(data_version=version, value_kind="integer")


def physical_table_sources(*, freshness: SourceFreshnessConfig | None) -> tuple[SourceEntry, ...]:
    """Return the orders, customers, and payments physical table sources."""

    return tuple(
        SourceEntry(name=name, schema="raw", table=name, freshness=freshness)
        for name in ("orders", "customers", "payments")
    )


def plan_freshness(
    case: DirectSourceFreshnessPropagationTestCase, adapter: DuckDbAdapter, connection: Any
) -> DirectSourceFreshnessPlanningResult:
    sources: dict[str, SourceEntry] = {
        name: SourceEntry(name=name) for name in case.unknown_source_names
    }
    for name in case.changed_source_names:
        sources[name] = SourceEntry(
            name=name,
            freshness=SourceFreshnessConfig(
                strategy=SourceFreshnessStrategy.SQL,
                value_kind=SourceFreshnessValueKind.INTEGER,
                query="SELECT 1 AS data_version",
            ),
        )
    for name in case.error_source_names:
        sources[name] = SourceEntry(
            name=name,
            freshness=SourceFreshnessConfig(
                strategy=SourceFreshnessStrategy.SQL,
                value_kind=SourceFreshnessValueKind.TIMESTAMP,
                query="SELECT TIMESTAMP '2000-01-01' AS data_version",
                age_policy=SourceFreshnessAgePolicy(warn_after="1h", error_after="2h"),
            ),
        )
    project: CompiledProject = CompiledProject(
        run_id="test_run",
        effective_target_name=None,
        effective_connection={},
        effective_vars={},
        models=(
            build_selection_model(key=model_key("orders"), name="orders", materialized="table"),
        ),
    )
    scope: PlannerScope = PlannerScope(
        upstream_deps={},
        downstream_deps=downstream_deps_from_edges(case.downstream_edges),
        all_keys={},
        models_by_name={},
        selected_keys=frozenset(),
        execution_order=(),
    )
    relations: PlannerRelationsContext = PlannerRelationsContext(
        model_locations={},
        seed_locations={},
        function_locations={},
        source_map=sources,
        source_read_map=sources,
        python_source_read_map={},
        source_warehouse_columns={},
        star_exclude_keyword="EXCLUDE",
    )

    def plan(schemas: frozenset[str]) -> DirectSourceFreshnessPlanningResult:
        return build_planner_source_freshness_result(
            project=project,
            dialect=Dialect(adapter),
            reads=live_reads(adapter=adapter, connection=connection),
            scope=scope,
            relations=relations,
            freshness_state_schemas=schemas,
        )

    # Record the old timestamp first so the age error blocks readers without a version change.
    schemas: set[str] = set()
    for name in case.error_source_names:
        records: dict[str, SourceFreshnessRecord] = {
            record.source_name: record for record in plan(frozenset()).observed_records
        }
        write_source_freshness_records(
            connection=connection,
            execute=adapter.execute,
            database=None,
            schema="main",
            records=(records[name],),
            renderers=SourceFreshnessRenderers(
                render_qualified_name=adapter.render_qualified_name,
                render_framework_type=adapter.render_framework_type,
                render_insert_records_sql=adapter.render_insert_source_freshness_records_sql,
            ),
        )
        schemas.add("main")
    return plan(frozenset(schemas))
