"""Local scenario runs: fixtures converted by SQLBabel into DuckDB tables, then the scenario."""

from __future__ import annotations

import csv
from collections.abc import Callable, Mapping
from dataclasses import dataclass, replace
from functools import partial
from pathlib import Path
from typing import Any

from sqlbuild._native import (
    CompiledRelationLocation,
    CursorBounds,
    FunctionPlanEntry,
    MaterializationType,
    ModelPlanEntry,
    PlanAction,
    ScenarioArtifactKind,
    ScenarioAssertionExpectationPlan,
    ScenarioExecutionPlan,
    ScenarioExpectedExpectationPlan,
    ScenarioFixturePlan,
    ScenarioRelationPlan,
    SeedPlanEntry,
    SourceEntry,
    cursor_sentinel_to_token,
    empty_cursor_window,
    error_code,
    error_help,
    replace_cursor_markers,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.duckdb_backed_adapter import DuckDbBackedAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.contract.types import TablePromotionMode, TypeFamily
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.compiler.compile.types import FunctionLanguage
from sqlbuild.cursor_algebra.types import BoundSentinel
from sqlbuild.errors.contracts.exceptions import LocalRunRefusedError
from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
from sqlbuild.executor.functions.main._execute import execute_function
from sqlbuild.executor.local.constants import (
    CANNOT_RUN_LOCALLY_CODE,
    CONVERTED_DIALECT,
    LOCAL_SESSION_SQL,
    STATEMENT_CONSTRUCT,
)
from sqlbuild.executor.local.main._local_failure_refusal import local_failure_refusal
from sqlbuild.executor.local.main._local_seeds import load_local_seed, local_seed_cast, seed_columns
from sqlbuild.executor.local.main._prune_local_conversion_cache import (
    prune_local_conversion_cache,
)
from sqlbuild.executor.local.main._use_local_conversion_cache import use_local_conversion_cache
from sqlbuild.executor.local.models import LocalRefusal, LocalSeed, LocalSeedCast
from sqlbuild.executor.run.constants import CLOSING_SEMICOLON
from sqlbuild.executor.run.main._table_cursor import resolve_table_cursor
from sqlbuild.executor.run.models import (
    ModelExecutionResult,
    ModelMaterializationContext,
    TableCursorResolution,
)
from sqlbuild.executor.scenario._helpers.execution.model_execution import execute_scenario_models
from sqlbuild.executor.scenario._helpers.lifecycle.expectations import (
    execute_scenario_assertion_expectations,
    execute_scenario_expected_expectations,
)
from sqlbuild.executor.scenario._helpers.lifecycle.failures import first_failure_details
from sqlbuild.executor.scenario._helpers.local.sql import (
    convert_sql_for_local_duckdb,
    local_table_name,
    replace_local_relations,
    snowflake_type,
)
from sqlbuild.executor.scenario.classes.running_scenarios import RunningScenarios
from sqlbuild.executor.scenario.constants import (
    MODEL_RESOURCE_KIND,
    SCENARIO_EXEC_ASSERTION_ERRORED,
    SCENARIO_EXEC_ASSERTION_FAILED,
    SCENARIO_EXEC_EXPECTED_ERRORED,
    SCENARIO_EXEC_EXPECTED_FAILED,
    SCENARIO_EXEC_SEED_FAILED,
    SCENARIO_LOCAL_FUNCTION_FAILED,
    SCENARIO_LOCAL_INTERNAL,
    SCENARIO_LOCAL_MODEL_FAILED,
)
from sqlbuild.executor.scenario.exceptions import LocalSqlRefusedError
from sqlbuild.executor.scenario.main._fixtures import execute_scenario_fixture
from sqlbuild.executor.scenario.main._timed_out_result import timed_out_scenario_result
from sqlbuild.executor.scenario.models import (
    LocalConversion,
    LocalSql,
    ScenarioAssertionExpectationExecutionResult,
    ScenarioExpectedExpectationExecutionResult,
    ScenarioFailureDetails,
    ScenarioFixtureExecutionResult,
    ScenarioRunResult,
)
from sqlbuild.executor.scenario.types import ScenarioLocalRunStatus
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.classes.item_deadline import ItemDeadline
from sqlbuild.runtime.execution_limits.main.item_deadline_scope import item_deadline_scope
from sqlbuild.runtime.execution_limits.models import ItemTimeoutPolicy
from sqlbuild.runtime.execution_limits.types import ItemKind
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)

_LOCAL_STEP_FAILED_MESSAGE: str = "local scenario step failed"
_CANNOT_RUN_LOCALLY_HELP: str = "Run this scenario on the warehouse with --run-on warehouse."
_FIXTURE_RESOURCE_KIND: str = "fixture"
_TYPE_REASON_CATEGORY: str = "fixture type"
_FIXTURE_REASON_CATEGORY: str = "fixture"
_MEMORY_DATABASE: str = ":memory:"
_CAST_ATTEMPTS: int = 4
_ENFORCED_ALIAS: str = "__sqb_type_enforced"
_CAST_TABLE_SUFFIX: str = "__sqb_cast"
_SEED_TEXT_SUFFIX: str = "__sqb_text"
_CAST_MATERIALIZATIONS: frozenset[MaterializationType] = frozenset(
    {MaterializationType.TABLE, MaterializationType.INCREMENTAL}
)
_VARIANT_TYPE: str = "VARIANT"
_SEMI_STRUCTURED_TYPES: frozenset[str] = frozenset({"ARRAY", "OBJECT"})


@dataclass(frozen=True)
class _LocalSeedLoad:
    """A seed the scenario reads without a fixture: its file, its DuckDB table and typing SQL."""

    seed: LocalSeed
    table: str
    cast: LocalSeedCast


@dataclass(frozen=True)
class _LocalInputs:
    """The fixture tables a local run created, and their columns as SQLBabel's schema."""

    fixture_results: tuple[ScenarioFixtureExecutionResult, ...]
    relations: Mapping[str, list[list[str]]]


def execute_local_scenario_run(
    *,
    project_dir: Path,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    promotion_mode: TablePromotionMode,
    source_dialect: str | None,
    running: RunningScenarios | None = None,
    conversion: LocalConversion | None = None,
    timeout: ItemTimeoutPolicy | None = None,
) -> ScenarioRunResult:
    """Run one scenario in a run-scoped DuckDB database, its fixtures converted by SQLBabel."""

    resolved_conversion: LocalConversion = conversion or LocalConversion()
    run_dir: Path = project_dir / "target" / "run" / "scenarios" / scenario_plan.name
    run_dir.mkdir(parents=True, exist_ok=True)
    use_local_conversion_cache(project_dir)
    duckdb_path: Path = run_dir / "local.duckdb"
    _remove_local_duckdb_files(duckdb_path)
    connection: Any = (
        adapter.connect_local_replay(duckdb_path)
        if isinstance(adapter, DuckDbBackedAdapter)
        else adapter.connect({"database": str(duckdb_path)})
    )
    if running is not None:
        running.start(scenario_plan=scenario_plan, connection=connection)
    deadline: ItemDeadline | None = None
    try:
        with item_deadline_scope(
            kind=ItemKind.SCENARIO,
            name=scenario_plan.name,
            policy=timeout,
            adapter=adapter,
            connection=connection,
        ) as deadline:
            result: ScenarioRunResult = _run_local_scenario(
                scenario_plan=scenario_plan,
                adapter=adapter,
                connection=connection,
                promotion_mode=promotion_mode,
                source_dialect=source_dialect,
                conversion=resolved_conversion,
                duckdb_path=duckdb_path,
            )
    except Exception as exc:
        result = _with_local_refusal(
            failed_result(
                ScenarioRunResult,
                error=exc,
                code=error_code(error=exc, fallback_code=SCENARIO_LOCAL_INTERNAL),
                scenario_name=scenario_plan.name,
                local_status=ScenarioLocalRunStatus.ERROR,
                retained=True,
                local_duckdb_path=duckdb_path,
                error_help=error_help(exc),
                local_refusal=_run_refusal(name=scenario_plan.name, error=exc),
            )
        )
    finally:
        if running is not None:
            running.finish(connection=connection)
        adapter.close(connection)
        _ = prune_local_conversion_cache()

    if deadline is not None and deadline.expired and result.status != ExecutionStatus.SUCCESS:
        return timed_out_scenario_result(result=result, report=deadline.report())
    return result


def _run_local_scenario(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    promotion_mode: TablePromotionMode,
    source_dialect: str | None,
    conversion: LocalConversion,
    duckdb_path: Path,
) -> ScenarioRunResult:
    seeds: tuple[_LocalSeedLoad, ...] = _local_seed_loads(
        scenario_plan=scenario_plan, source_dialect=source_dialect, conversion=conversion
    )
    for sql in LOCAL_SESSION_SQL:
        _ = adapter.execute(connection=connection, sql=sql)
    inputs: _LocalInputs = _create_local_fixtures(
        scenario_plan=scenario_plan,
        source_dialect=source_dialect,
        conversion=conversion,
        adapter=adapter,
        connection=connection,
    )
    if _has_failed(inputs.fixture_results):
        return _local_result(
            scenario_plan=scenario_plan,
            local_status=ScenarioLocalRunStatus.ERROR,
            duckdb_path=duckdb_path,
            fixture_results=inputs.fixture_results,
            failure=first_failure_details(
                results=inputs.fixture_results,
                fallback_message=_LOCAL_STEP_FAILED_MESSAGE,
            ),
        )
    seed_results: tuple[SeedExecutionResult, ...] = _load_local_seeds(
        scenario_name=scenario_plan.name, seeds=seeds, adapter=adapter, connection=connection
    )
    if _has_failed(seed_results):
        return replace(
            _local_result(
                scenario_plan=scenario_plan,
                local_status=ScenarioLocalRunStatus.ERROR,
                duckdb_path=duckdb_path,
                fixture_results=inputs.fixture_results,
                failure=first_failure_details(
                    results=seed_results, fallback_message=_LOCAL_STEP_FAILED_MESSAGE
                ),
            ),
            seed_results=seed_results,
        )
    local_plan, macros, convert_model = _build_local_execution_plan(
        scenario_plan=scenario_plan,
        relations={**inputs.relations, **_seed_relations(seeds)},
        source_dialect=source_dialect,
        conversion=conversion,
    )
    for macro in macros:
        _ = adapter.execute(connection=connection, sql=macro)
    result: ScenarioRunResult = _execute_local_plan(
        prepare=partial(
            _bound_local_model,
            scenario_plan=local_plan,
            adapter=adapter,
            connection=connection,
            convert_model=convert_model,
        ),
        scenario_plan=local_plan,
        adapter=adapter,
        connection=connection,
        run_id=f"local-{scenario_plan.name}",
        promotion_mode=promotion_mode,
        source_dialect=source_dialect,
        duckdb_path=duckdb_path,
        fixture_results=inputs.fixture_results,
    )
    return replace(result, seed_results=seed_results)


def local_scenario_refusals(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    source_dialect: str | None,
    conversion: LocalConversion,
) -> tuple[dict[str, object], ...]:
    """Why a scenario cannot run locally, from its fixtures created in an in-memory DuckDB."""

    connection: Any = adapter.connect({"database": _MEMORY_DATABASE})
    try:
        seeds: tuple[_LocalSeedLoad, ...] = _local_seed_loads(
            scenario_plan=scenario_plan, source_dialect=source_dialect, conversion=conversion
        )
        for sql in LOCAL_SESSION_SQL:
            _ = adapter.execute(connection=connection, sql=sql)
        inputs: _LocalInputs = _create_local_fixtures(
            scenario_plan=scenario_plan,
            source_dialect=source_dialect,
            conversion=conversion,
            adapter=adapter,
            connection=connection,
        )
        if _has_failed(inputs.fixture_results):
            return _failed_fixture_refusals(inputs.fixture_results)
        _ = _build_local_execution_plan(
            scenario_plan=scenario_plan,
            relations={**inputs.relations, **_seed_relations(seeds)},
            source_dialect=source_dialect,
            conversion=conversion,
        )
    except LocalSqlRefusedError as refused:
        return tuple(dict(refusal) for refusal in refused.refusals)
    finally:
        adapter.close(connection)
    return ()


def _failed_fixture_refusals(
    results: tuple[ScenarioFixtureExecutionResult, ...],
) -> tuple[dict[str, object], ...]:
    """A fixture DuckDB could not create: a SQLBabel guard's raise, or the fixture's own error."""

    refusals: list[dict[str, object]] = []
    result: ScenarioFixtureExecutionResult
    for result in results:
        if result.status != ExecutionStatus.FAILED:
            continue
        name: str = f"__{result.kind.value}__{result.logical_name}"
        message: str = result.error_message or "DuckDB could not create the fixture"
        refused: LocalRunRefusedError | None = local_failure_refusal(message)
        refusals.append(
            dict[str, object](
                category=_FIXTURE_REASON_CATEGORY,
                construct=name,
                reason=message,
                help=f"fix fixture `{name}` or rewrite it with plain values",
            )
            if refused is None
            else dict[str, object](
                category=refused.category,
                construct=refused.construct,
                reason=refused.message,
                help=refused.help,
            )
        )
    return tuple(refusals)


def _local_seed_loads(
    *, scenario_plan: ScenarioExecutionPlan, source_dialect: str | None, conversion: LocalConversion
) -> tuple[_LocalSeedLoad, ...]:
    """The seeds the scenario reads without a fixture, to load from file; refused if one can't."""

    loads: list[_LocalSeedLoad] = []
    refusals: list[dict[str, object]] = []
    seed_entry: SeedPlanEntry
    for seed_entry in scenario_plan.seed_entries:
        seed: LocalSeed = LocalSeed(
            name=seed_entry.name,
            file_path=seed_entry.file_path,
            path=conversion.seed_files.get(seed_entry.name, str(seed_entry.file_path)),
            columns=tuple((column.name, column.type) for column in seed_entry.columns),
            csv_settings=seed_entry.csv_settings,
        )
        table: str = local_table_name(kind=ScenarioArtifactKind.SEED, logical_name=seed.name)
        cast: LocalSeedCast | tuple[LocalRefusal, ...] = local_seed_cast(
            seed=seed,
            text_table=f"{table}{_SEED_TEXT_SUFFIX}",
            dialect=source_dialect,
            time_zone=conversion.time_zone,
            help=f"give the scenario rows for it in a `__seed__{seed.name}` fixture",
        )
        if isinstance(cast, LocalSeedCast):
            loads.append(_LocalSeedLoad(seed=seed, table=table, cast=cast))
            continue
        refusals.extend(
            dict[str, object](
                category=refusal.category,
                construct=refusal.construct,
                reason=refusal.reason,
                help=refusal.help,
            )
            for refusal in cast
        )
    if refusals:
        raise LocalSqlRefusedError(
            f"Scenario '{scenario_plan.name}' reads a seed that can't load locally: "
            + "; ".join(str(refusal["reason"]) for refusal in refusals),
            refusals=tuple(refusals),
        )
    return tuple(loads)


def _load_local_seeds(
    *,
    scenario_name: str,
    seeds: tuple[_LocalSeedLoad, ...],
    adapter: BaseAdapter,
    connection: Any,
) -> tuple[SeedExecutionResult, ...]:
    """Load each seed's file into its DuckDB table, as `sqb seed` loads it into the warehouse."""

    import duckdb

    results: list[SeedExecutionResult] = []
    load: _LocalSeedLoad
    for load in seeds:
        with ResourceAttemptLifecycle(
            resource_id=f"scenario:{scenario_name}:seed:{load.seed.name}",
            resource_kind="seed",
            resource_name=load.seed.name,
            run_id=f"local-{scenario_name}",
        ) as lifecycle:
            try:
                load_local_seed(
                    seed=load.seed,
                    cast=load.cast,
                    text_table=f"{load.table}{_SEED_TEXT_SUFFIX}",
                    destination=f'"{load.table}"',
                    execute=partial(adapter.execute, connection=connection),
                )
            except duckdb.InterruptException:
                raise
            except (OSError, ValueError, csv.Error, duckdb.Error) as error:
                result: SeedExecutionResult = failed_result(
                    SeedExecutionResult,
                    reason=(
                        f"scenario seed '{load.seed.name}' failed to load from {load.seed.path}"
                    ),
                    error=error,
                    code=SCENARIO_EXEC_SEED_FAILED,
                    seed_name=load.seed.name,
                    error_help=(
                        f"Check the seed file {load.seed.path} and its declared column types."
                    ),
                )
                lifecycle.failed(error_code=result.error_code)
                return (*results, result)
        results.append(
            SeedExecutionResult(seed_name=load.seed.name, status=ExecutionStatus.SUCCESS)
        )
    return tuple(results)


def _seed_relations(seeds: tuple[_LocalSeedLoad, ...]) -> dict[str, list[list[str]]]:
    """Each loaded seed's table and declared columns, as SQLBabel's schema names them."""

    return {load.table.upper(): seed_columns(load.seed) for load in seeds}


def _create_local_fixtures(
    *,
    scenario_plan: ScenarioExecutionPlan,
    source_dialect: str | None,
    conversion: LocalConversion,
    adapter: BaseAdapter,
    connection: Any,
) -> _LocalInputs:
    """Convert and create each fixture in planned order; later fixtures read earlier ones."""

    replacements: dict[str, str] = _build_relation_replacements(scenario_plan=scenario_plan)
    relations: dict[str, list[list[str]]] = {}
    results: list[ScenarioFixtureExecutionResult] = []
    fixture_plan: ScenarioFixturePlan
    for fixture_plan in scenario_plan.fixture_plans:
        table: str = local_table_name(
            kind=fixture_plan.kind, logical_name=fixture_plan.logical_name
        )
        fixture_name: str = f"__{fixture_plan.kind.value}__{fixture_plan.logical_name}"
        local: LocalSql = _converted_fixture(
            sql=replace_local_relations(sql=fixture_plan.sql, relation_replacements=replacements),
            fixture_name=fixture_name,
            scenario_plan=scenario_plan,
            source_dialect=source_dialect,
            conversion=conversion,
            relations=relations,
        )
        for macro in local.macros:
            _ = adapter.execute(connection=connection, sql=macro)
        result: ScenarioFixtureExecutionResult = execute_scenario_fixture(
            scenario_name=scenario_plan.name,
            fixture_plan=replace(fixture_plan, destination=_local_target(table), sql=local.sql),
            adapter=adapter,
            connection=connection,
            schema_prepared=True,
        )
        results.append(result)
        if result.status == ExecutionStatus.FAILED:
            break
        declared: Mapping[str, str] = conversion.relation_columns.get(
            (fixture_plan.kind, fixture_plan.logical_name), {}
        )
        if source_dialect == CONVERTED_DIALECT:
            _cast_to_declared_types(
                adapter=adapter,
                connection=connection,
                table=table,
                declared=declared,
                convert=partial(
                    convert_sql_for_local_duckdb,
                    source_dialect=source_dialect,
                    time_zone=conversion.time_zone,
                    resource=(scenario_plan.name, _FIXTURE_RESOURCE_KIND, fixture_name),
                ),
            )
        relations[table.upper()] = _fixture_columns(
            adapter=adapter,
            connection=connection,
            table=table,
            fixture_name=fixture_name,
            declared=declared,
        )
    return _LocalInputs(fixture_results=tuple(results), relations=relations)


def _converted_fixture(
    *,
    sql: str,
    fixture_name: str,
    scenario_plan: ScenarioExecutionPlan,
    source_dialect: str | None,
    conversion: LocalConversion,
    relations: Mapping[str, list[list[str]]],
) -> LocalSql:
    """The fixture's DuckDB SQL; a refusal names the fixture and asks for plain values."""

    try:
        return convert_sql_for_local_duckdb(
            sql=sql,
            source_dialect=source_dialect,
            schema={"relations": dict(relations)},
            time_zone=conversion.time_zone,
            resource=(scenario_plan.name, _FIXTURE_RESOURCE_KIND, fixture_name),
            file=conversion.scenario_files.get(scenario_plan.name),
        )
    except LocalSqlRefusedError as refused:
        raise LocalSqlRefusedError(
            str(refused),
            refusals=tuple(
                {**refusal, "help": f"rewrite fixture `{fixture_name}` with plain values"}
                for refusal in refused.refusals
            ),
        ) from refused


def _cast_to_declared_types(
    *,
    adapter: BaseAdapter,
    connection: Any,
    table: str,
    declared: Mapping[str, str],
    convert: Callable[..., LocalSql],
) -> None:
    """Cast text to declared non-text types and back, as a warehouse does; a failure keeps all."""

    import duckdb

    listed: list[list[str]] = [
        [str(row[0]), snowflake_type(str(row[1])) or ""]
        for row in adapter.execute(connection=connection, sql=f'DESCRIBE "{table}"').fetchall()
    ]
    targets: list[str | None] = [
        target
        if (target := declared.get(name.upper())) and own and _converts_text(own=own, target=target)
        else None
        for name, own in listed
    ]
    if not any(targets):
        return
    identifiers: list[str] = ['"' + name.replace('"', '""') + '"' for name, _ in listed]
    projection: list[str] = [
        identifier if target is None else f"CAST({identifier} AS {target}) AS {identifier}"
        for identifier, target in zip(identifiers, targets, strict=True)
    ]
    staged: str = f"{table}{_CAST_TABLE_SUFFIX}"
    try:
        local_sql: LocalSql = convert(
            sql=f'SELECT {", ".join(projection)} FROM "{table.upper()}"',
            schema={"relations": {table.upper(): listed}},
        )
        for macro in local_sql.macros:
            _ = adapter.execute(connection=connection, sql=macro)
        _ = adapter.execute(
            connection=connection, sql=f'CREATE TABLE "{staged}" AS {local_sql.sql}'
        )
    except duckdb.InterruptException:
        raise
    except (LocalSqlRefusedError, duckdb.Error):
        return
    _ = adapter.execute(connection=connection, sql=f'DROP TABLE "{table}"')
    _ = adapter.execute(connection=connection, sql=f'ALTER TABLE "{staged}" RENAME TO "{table}"')


def _converts_text(*, own: str, target: str) -> bool:
    """Whether one of the two types is text and the other isn't, which a warehouse converts."""

    own_text: bool = normalize_type(type_sql=own, dialect=CONVERTED_DIALECT).family == (
        TypeFamily.STRING
    )
    target_text: bool = normalize_type(type_sql=target, dialect=CONVERTED_DIALECT).family == (
        TypeFamily.STRING
    )
    return own_text != target_text


def _fixture_column_type(*, declared: str | None, listed: str | None) -> str | None:
    """The declared type if it holds the same kind of value as the fixture column, else its own."""

    if declared is None or listed is None:
        return declared or listed
    same_family: bool = (
        normalize_type(type_sql=declared, dialect=CONVERTED_DIALECT).family
        == normalize_type(type_sql=listed, dialect=CONVERTED_DIALECT).family
    )
    return declared if same_family else listed


def _fixture_columns(
    *,
    adapter: BaseAdapter,
    connection: Any,
    table: str,
    fixture_name: str,
    declared: Mapping[str, str],
) -> list[list[str]]:
    """The created table's columns with Snowflake types: declared where the project types them."""

    rows: list[tuple[Any, ...]] = adapter.execute(
        connection=connection, sql=f'DESCRIBE "{table}"'
    ).fetchall()
    columns: list[list[str]] = []
    for row in rows:
        name: str = str(row[0])
        local_type: str = str(row[1])
        column_type: str | None = _fixture_column_type(
            declared=declared.get(name.upper()), listed=snowflake_type(local_type)
        )
        if column_type is None:
            reason: str = (
                f"fixture `{fixture_name}` column {name} has DuckDB type {local_type}, "
                "which has no Snowflake type"
            )
            raise LocalSqlRefusedError(
                reason,
                refusals=(
                    {
                        "category": _TYPE_REASON_CATEGORY,
                        "construct": local_type,
                        "reason": reason,
                        "help": f"rewrite fixture `{fixture_name}` with plain values",
                    },
                ),
            )
        columns.append([name.upper(), column_type])
    return columns


def _build_local_execution_plan(
    *,
    scenario_plan: ScenarioExecutionPlan,
    relations: Mapping[str, list[list[str]]],
    source_dialect: str | None,
    conversion: LocalConversion,
) -> tuple[ScenarioExecutionPlan, tuple[str, ...], Callable[..., tuple[LocalSql, frozenset[str]]]]:
    """The local scenario plan, the DuckDB macros its SQL calls, and the run's model conversion."""

    relation_replacements: dict[str, str] = _build_relation_replacements(
        scenario_plan=scenario_plan
    )
    relation_plan: ScenarioRelationPlan = _build_local_relation_plan(scenario_plan=scenario_plan)
    schema: dict[str, object] = {
        "relations": {
            **relations,
            **_model_relations(scenario_plan=scenario_plan, conversion=conversion),
        }
    }

    macros: list[str] = []

    def convert(*, sql: str, resource_kind: str, resource_name: str) -> LocalSql:
        return convert_sql_for_local_duckdb(
            sql=replace_local_relations(sql=sql, relation_replacements=relation_replacements),
            source_dialect=source_dialect,
            schema=schema,
            time_zone=conversion.time_zone,
            resource=(scenario_plan.name, resource_kind, resource_name),
            file=conversion.model_files.get(resource_name)
            if resource_kind == MODEL_RESOURCE_KIND
            else None,
        )

    function_entries: list[FunctionPlanEntry] = []
    function_entry: FunctionPlanEntry
    for function_entry in scenario_plan.function_entries:
        function_sql: str = replace_local_relations(
            sql=function_entry.body_sql, relation_replacements=relation_replacements
        )
        if function_entry.language == FunctionLanguage.SQL:
            function_local: LocalSql = convert(
                sql=function_entry.body_sql,
                resource_kind=str(function_entry.key.resource_type),
                resource_name=function_entry.name,
            )
            macros.extend(function_local.macros)
            function_sql = function_local.sql
        function_entries.append(replace(function_entry, body_sql=function_sql))

    convert_model: Callable[..., tuple[LocalSql, frozenset[str]]] = partial(
        _converted_model, convert=convert, dialect=source_dialect
    )
    model_entries: list[ModelPlanEntry] = []
    entry: ModelPlanEntry
    for entry in scenario_plan.model_entries:
        if _binds_cursor_at_run(entry):
            _ = convert_model(entry=replace(entry, resolved_sql=_window_probe_sql(entry)))
            model_entries.append(
                replace(
                    entry,
                    destination=relation_plan.model_locations[entry.name],
                    pre_hooks=None,
                    post_hooks=None,
                    type_enforcement=False,
                    cursor_input_relations=tuple(
                        replace(
                            relation,
                            relation=replace_local_relations(
                                sql=relation.relation, relation_replacements=relation_replacements
                            ),
                        )
                        for relation in entry.cursor_input_relations
                    ),
                )
            )
            continue
        model_local, cast = convert_model(entry=entry)
        macros.extend(model_local.macros)
        model_entries.append(
            replace(
                entry,
                destination=relation_plan.model_locations[entry.name],
                resolved_sql=model_local.sql,
                pre_hooks=None,
                post_hooks=None,
                type_enforcement=False,
                contract_columns=_local_contract_columns(columns=entry.contract_columns, cast=cast),
            )
        )

    expected_expectations: list[ScenarioExpectedExpectationPlan] = []
    expected_expectation: ScenarioExpectedExpectationPlan
    for expected_expectation in scenario_plan.expected_expectations:
        expected_local: LocalSql = convert(
            sql=expected_expectation.expected_sql,
            resource_kind="expected comparison",
            resource_name=expected_expectation.model_name,
        )
        macros.extend(expected_local.macros)
        expected_expectations.append(
            replace(
                expected_expectation,
                actual_destination=relation_plan.model_locations[expected_expectation.model_name],
                expected_sql=expected_local.sql,
            )
        )

    assertion_expectations: list[ScenarioAssertionExpectationPlan] = []
    assertion_expectation: ScenarioAssertionExpectationPlan
    for assertion_expectation in scenario_plan.assertion_expectations:
        assertion_local: LocalSql = convert(
            sql=assertion_expectation.sql,
            resource_kind="assertion",
            resource_name=assertion_expectation.name,
        )
        macros.extend(assertion_local.macros)
        assertion_expectations.append(replace(assertion_expectation, sql=assertion_local.sql))

    local_plan: ScenarioExecutionPlan = replace(
        scenario_plan,
        relation_plan=relation_plan,
        fixture_plans=(),
        seed_entries=(),
        function_entries=tuple(function_entries),
        model_entries=tuple(model_entries),
        expected_expectations=tuple(expected_expectations),
        assertion_expectations=tuple(assertion_expectations),
    )
    return local_plan, tuple(dict.fromkeys(macros)), convert_model


def _binds_cursor_at_run(entry: ModelPlanEntry) -> bool:
    """Whether the model's SQL waits for the cursor window its run reads from its inputs."""

    return BoundSentinel.START in entry.resolved_sql or BoundSentinel.END in entry.resolved_sql


def _window_probe_sql(entry: ModelPlanEntry) -> str:
    """The model's SQL bound to the empty window, so a refused bound type shows before the run."""

    window: CursorBounds = empty_cursor_window(
        cursor_type=entry.cursor_type, cursor_start=entry.cursor_start
    )
    return replace_cursor_markers(
        sql=entry.resolved_sql,
        start_sql=cursor_sentinel_to_token(sentinel=window.start),
        end_sql=cursor_sentinel_to_token(sentinel=window.end),
    )


def _bound_local_model(
    *,
    entry: ModelPlanEntry,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    convert_model: Callable[..., tuple[LocalSql, frozenset[str]]],
) -> ModelPlanEntry:
    """`entry` bound to the window its local inputs give, as on the warehouse, then converted."""

    if not _binds_cursor_at_run(entry):
        return entry
    relation_plan: ScenarioRelationPlan = scenario_plan.relation_plan
    resolution: TableCursorResolution = resolve_table_cursor(
        context=ModelMaterializationContext(
            entry=replace(entry, action=PlanAction.CREATE_TABLE),
            adapter=adapter,
            connection=connection,
            model_locations=relation_plan.model_locations,
            seed_locations=relation_plan.seed_locations,
            source_map=relation_plan.source_map,
            python_source_read_map=relation_plan.source_map,
            model_audits=(),
            run_id=f"local-{scenario_plan.name}",
            query_change_tracking=False,
        )
    )
    try:
        local, cast = convert_model(entry=replace(entry, resolved_sql=resolution.resolved_sql))
    except LocalSqlRefusedError as refused:
        first: Mapping[str, Any] = refused.refusals[0] if refused.refusals else {}
        raise LocalRunRefusedError(
            str(first.get("reason") or refused),
            category=str(first.get("category") or ""),
            construct=str(first.get("construct") or STATEMENT_CONSTRUCT),
        ) from refused
    for macro in local.macros:
        _ = adapter.execute(connection=connection, sql=macro)
    return replace(
        entry,
        resolved_sql=local.sql,
        cursor_input_relations=(),
        cursor_bounds=resolution.bounds,
        empty_cursor_inputs=resolution.empty_cursor_inputs,
        waiting_on_empty_inputs=resolution.waiting_on_empty_inputs,
        contract_columns=_local_contract_columns(columns=entry.contract_columns, cast=cast),
    )


def _converted_model(
    *, entry: ModelPlanEntry, convert: Callable[..., LocalSql], dialect: str | None
) -> tuple[LocalSql, frozenset[str]]:
    """The model's DuckDB SQL cast to its declared types where SQLBabel can, and which it cast."""

    declared: dict[str, str] = _enforced_types(entry)
    for _attempt in range(_CAST_ATTEMPTS):
        if not declared:
            break
        enforced_sql, casts = _type_enforced_sql(entry=entry, declared=declared, dialect=dialect)
        try:
            return convert(
                sql=enforced_sql, resource_kind=MODEL_RESOURCE_KIND, resource_name=entry.name
            ), frozenset(casts)
        except LocalSqlRefusedError as refused:
            refused_keys: set[str] = _refused_casts(casts=casts, refusals=refused.refusals)
            declared = (
                {key: value for key, value in declared.items() if key not in refused_keys}
                if refused_keys
                else {}
            )
    return convert(
        sql=entry.resolved_sql, resource_kind=MODEL_RESOURCE_KIND, resource_name=entry.name
    ), frozenset()


def _refused_casts(
    *, casts: Mapping[str, tuple[int, int]], refusals: tuple[Mapping[str, Any], ...]
) -> set[str]:
    """The columns whose cast holds the start of one of SQLBabel's refusals."""

    starts: list[int] = [int((refusal.get("span") or {}).get("start", -1)) for refusal in refusals]
    refused: set[str] = set()
    key: str
    span: tuple[int, int]
    for key, span in casts.items():
        start: int
        for start in starts:
            if span[0] <= start < span[1]:
                refused.add(key)
    return refused


def _enforced_types(entry: ModelPlanEntry) -> dict[str, str]:
    """Each declared column type a warehouse build of the model casts its output to."""

    if (
        not entry.type_enforcement
        or entry.materialization_type not in _CAST_MATERIALIZATIONS
        or entry.expected_output_columns is None
    ):
        return {}
    return {
        column_name_key(column.name): column.type
        for column in entry.declared_columns
        if column.type
    }


def _type_enforced_sql(
    *, entry: ModelPlanEntry, declared: Mapping[str, str], dialect: str | None
) -> tuple[str, dict[str, tuple[int, int]]]:
    """The model's SQL with `declared` output columns cast, and where each cast is in it."""

    prefix: str = "SELECT "
    projection: list[str] = []
    casts: dict[str, tuple[int, int]] = {}
    offset: int = len(prefix)
    spellings: dict[str, str] = {
        column_name_key(column.name): column.name
        for column in (*entry.contract_columns, *entry.declared_columns)
    }
    name: str
    for name in entry.expected_output_columns or ():
        key: str = column_name_key(name)
        identifier: str = _quoted_identifier(name=spellings.get(key, name), dialect=dialect)
        column_type: str | None = declared.get(key)
        column: str = f"{_ENFORCED_ALIAS}.{identifier}"
        item: str = (
            f"{column} AS {identifier}"
            if column_type is None
            else f"CAST({column} AS {column_type}) AS {identifier}"
        )
        if column_type is not None:
            casts[key] = (offset, offset + len(item))
        projection.append(item)
        offset += len(item) + len(", ")
    return (
        f"{prefix}{', '.join(projection)}\nFROM (\n"
        f"{CLOSING_SEMICOLON.sub('', entry.resolved_sql.strip())}\n) AS {_ENFORCED_ALIAS}",
        casts,
    )


def _quoted_identifier(*, name: str, dialect: str | None) -> str:
    """A column name quoted as the project's dialect resolves it, so any name projects safely."""

    if is_quoted_identifier(name):
        return name
    resolved: str = name.upper() if dialect == CONVERTED_DIALECT else name
    return '"' + resolved.replace('"', '""') + '"'


def _local_contract_columns(
    *, columns: tuple[ColumnInfo, ...], cast: frozenset[str]
) -> tuple[ColumnInfo, ...]:
    """Contract columns as local DuckDB holds them; a column cast to its type skips type checks."""

    return tuple(
        replace(column, type="")
        if column_name_key(column.name) in cast
        else replace(column, type=_VARIANT_TYPE)
        if column.type
        and normalize_type(type_sql=column.type, dialect=CONVERTED_DIALECT).normalized_name
        in _SEMI_STRUCTURED_TYPES
        else column
        for column in columns
    )


def _model_relations(
    *, scenario_plan: ScenarioExecutionPlan, conversion: LocalConversion
) -> dict[str, list[list[str]]]:
    """The scenario's model tables whose every column the project types, as SQLBabel's schema."""

    relations: dict[str, list[list[str]]] = {}
    model_name: str
    for model_name in scenario_plan.graph_plan.model_names:
        declared: tuple[tuple[str, str], ...] | None = conversion.model_columns.get(model_name)
        if not declared:
            continue
        table: str = local_table_name(kind=ScenarioArtifactKind.MODEL, logical_name=model_name)
        relations[table.upper()] = [[name.upper(), column_type] for name, column_type in declared]
    return relations


def _execute_local_plan(
    *,
    prepare: Callable[..., ModelPlanEntry],
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    promotion_mode: TablePromotionMode,
    source_dialect: str | None,
    duckdb_path: Path,
    fixture_results: tuple[ScenarioFixtureExecutionResult, ...],
) -> ScenarioRunResult:
    function_results: tuple[FunctionExecutionResult, ...] = _execute_local_functions(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
        run_id=run_id,
    )
    if _has_failed(function_results):
        return _local_result(
            scenario_plan=scenario_plan,
            local_status=ScenarioLocalRunStatus.ERROR,
            duckdb_path=duckdb_path,
            fixture_results=fixture_results,
            function_results=function_results,
            failure=first_failure_details(
                results=function_results,
                fallback_message=_LOCAL_STEP_FAILED_MESSAGE,
                fallback_code=SCENARIO_LOCAL_FUNCTION_FAILED,
            ),
        )

    model_results: tuple[ModelExecutionResult, ...] = execute_scenario_models(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
        run_id=run_id,
        promotion_mode=promotion_mode,
        contract_dialect=source_dialect,
        prepare=prepare,
    )
    if _has_failed(model_results):
        local_model_results: tuple[ModelExecutionResult, ...] = _with_local_model_error_codes(
            model_results
        )
        return _local_result(
            scenario_plan=scenario_plan,
            local_status=ScenarioLocalRunStatus.ERROR,
            duckdb_path=duckdb_path,
            fixture_results=fixture_results,
            function_results=function_results,
            model_results=local_model_results,
            failure=first_failure_details(
                results=local_model_results,
                fallback_message=_LOCAL_STEP_FAILED_MESSAGE,
                fallback_code=SCENARIO_LOCAL_MODEL_FAILED,
            ),
        )

    expected_results: tuple[ScenarioExpectedExpectationExecutionResult, ...]
    expected_results = _with_local_expected_check_error_codes(
        execute_scenario_expected_expectations(
            scenario_plan=scenario_plan,
            adapter=adapter,
            connection=connection,
        )
    )
    assertion_results: tuple[ScenarioAssertionExpectationExecutionResult, ...]
    assertion_results = _with_local_assertion_check_error_codes(
        execute_scenario_assertion_expectations(
            scenario_plan=scenario_plan,
            adapter=adapter,
            connection=connection,
        )
    )
    check_results: tuple[object, ...] = (*expected_results, *assertion_results)
    status: ScenarioLocalRunStatus = ScenarioLocalRunStatus.PASS
    failure: ScenarioFailureDetails | None = None
    if _has_local_check_error(check_results):
        status = ScenarioLocalRunStatus.ERROR
        failure = first_failure_details(
            results=check_results,
            fallback_message=_LOCAL_STEP_FAILED_MESSAGE,
            fallback_code=SCENARIO_LOCAL_MODEL_FAILED,
        )
    elif _has_failed(check_results):
        status = ScenarioLocalRunStatus.FAIL
        failure = first_failure_details(
            results=check_results, fallback_message=_LOCAL_STEP_FAILED_MESSAGE
        )
    return _local_result(
        scenario_plan=scenario_plan,
        local_status=status,
        duckdb_path=duckdb_path,
        fixture_results=fixture_results,
        function_results=function_results,
        model_results=model_results,
        expected_results=expected_results,
        assertion_results=assertion_results,
        failure=failure,
    )


def _execute_local_functions(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
) -> tuple[FunctionExecutionResult, ...]:
    results: list[FunctionExecutionResult] = []
    function_entry: FunctionPlanEntry
    for function_entry in scenario_plan.function_entries:
        resource_kind: str = str(function_entry.key.resource_type)
        with ResourceAttemptLifecycle(
            resource_id=(f"scenario:{scenario_plan.name}:{resource_kind}:{function_entry.name}"),
            resource_kind=resource_kind,
            resource_name=function_entry.name,
            run_id=run_id,
        ) as lifecycle:
            result: FunctionExecutionResult = execute_function(
                function_entry=function_entry,
                adapter=adapter,
                connection=connection,
                statement_recorder=StatementRecorder(),
                run_id=run_id,
                query_change_tracking=False,
            )
            if result.status == ExecutionStatus.FAILED:
                result = failed_result(
                    result,
                    reason=(
                        f"local function '{result.function_name}' failed: {result.error_message}"
                        if result.error_message is not None
                        else f"local function '{result.function_name}' failed"
                    ),
                    code=SCENARIO_LOCAL_FUNCTION_FAILED,
                    error_help=(
                        "Inspect the retained local DuckDB database and function definition."
                    ),
                )
                lifecycle.failed(error_code=result.error_code)
        results.append(result)
        if result.status == ExecutionStatus.FAILED:
            break
    return tuple(results)


def _local_names(
    scenario_plan: ScenarioExecutionPlan,
) -> dict[tuple[ScenarioArtifactKind, str], str]:
    """The DuckDB table of every fixture and model the scenario reads or builds."""

    graph: Any = scenario_plan.graph_plan
    kinds: tuple[tuple[ScenarioArtifactKind, tuple[str, ...]], ...] = (
        (ScenarioArtifactKind.SOURCE, graph.source_fixture_names),
        (ScenarioArtifactKind.REF, graph.ref_fixture_names),
        (ScenarioArtifactKind.DBT_REF, graph.dbt_ref_fixture_names),
        (
            ScenarioArtifactKind.SEED,
            (*graph.seed_fixture_names, *(entry.name for entry in scenario_plan.seed_entries)),
        ),
        (ScenarioArtifactKind.MODEL, graph.model_names),
    )
    names: dict[tuple[ScenarioArtifactKind, str], str] = {}
    for kind, logical_names in kinds:
        names.update(
            {(kind, name): local_table_name(kind=kind, logical_name=name) for name in logical_names}
        )
    return names


def _build_local_relation_plan(*, scenario_plan: ScenarioExecutionPlan) -> ScenarioRelationPlan:
    names: dict[tuple[ScenarioArtifactKind, str], str] = _local_names(scenario_plan)
    graph: Any = scenario_plan.graph_plan
    source_map: dict[str, SourceEntry] = dict(scenario_plan.relation_plan.source_map)
    source_fixture_locations: dict[str, CompiledRelationLocation] = {}
    source_name: str
    for source_name in graph.source_fixture_names:
        target: CompiledRelationLocation = _local_target(
            names[(ScenarioArtifactKind.SOURCE, source_name)]
        )
        source_fixture_locations[source_name] = target
        source_map[source_name] = replace(
            source_map[source_name],
            database=None,
            schema=None,
            table=None,
            expression=target.name,
            type_enforcement=False,
        )
    ref_fixture_locations: dict[str, CompiledRelationLocation] = {
        name: _local_target(names[(ScenarioArtifactKind.REF, name)])
        for name in graph.ref_fixture_names
    }
    seed_fixture_locations: dict[str, CompiledRelationLocation] = {
        name: _local_target(names[(ScenarioArtifactKind.SEED, name)])
        for name in graph.seed_fixture_names
    }
    seed_file_locations: dict[str, CompiledRelationLocation] = {
        entry.name: _local_target(names[(ScenarioArtifactKind.SEED, entry.name)])
        for entry in scenario_plan.seed_entries
    }
    return replace(
        scenario_plan.relation_plan,
        model_locations={
            **{
                name: _local_target(names[(ScenarioArtifactKind.MODEL, name)])
                for name in graph.model_names
            },
            **ref_fixture_locations,
        },
        seed_locations={**seed_file_locations, **seed_fixture_locations},
        source_map=source_map,
        source_fixture_locations=source_fixture_locations,
        ref_fixture_locations=ref_fixture_locations,
        dbt_ref_fixture_locations={
            name: _local_target(names[(ScenarioArtifactKind.DBT_REF, name)])
            for name in graph.dbt_ref_fixture_names
        },
        seed_fixture_locations=seed_fixture_locations,
    )


def _build_relation_replacements(*, scenario_plan: ScenarioExecutionPlan) -> dict[str, str]:
    """Each planned scenario relation name the SQL spells, mapped to its DuckDB table."""

    names: dict[tuple[ScenarioArtifactKind, str], str] = _local_names(scenario_plan)
    relation_plan: ScenarioRelationPlan = scenario_plan.relation_plan
    planned: tuple[tuple[ScenarioArtifactKind, Mapping[str, CompiledRelationLocation]], ...] = (
        (ScenarioArtifactKind.SOURCE, relation_plan.source_fixture_locations),
        (ScenarioArtifactKind.REF, relation_plan.ref_fixture_locations),
        (ScenarioArtifactKind.DBT_REF, relation_plan.dbt_ref_fixture_locations),
        (ScenarioArtifactKind.SEED, relation_plan.seed_fixture_locations),
        (
            ScenarioArtifactKind.SEED,
            {
                entry.name: relation_plan.seed_locations.get(entry.name, entry.destination)
                for entry in scenario_plan.seed_entries
            },
        ),
        (
            ScenarioArtifactKind.MODEL,
            {
                name: target
                for name, target in relation_plan.model_locations.items()
                if name not in scenario_plan.graph_plan.ref_fixture_names
            },
        ),
    )
    replacements: dict[str, str] = {}
    for kind, targets in planned:
        for name, target in targets.items():
            local_name: str | None = names.get((kind, name))
            if local_name is not None:
                replacements.update(_target_replacements(target=target, local_name=local_name))
    return replacements


def _local_result(
    *,
    scenario_plan: ScenarioExecutionPlan,
    local_status: ScenarioLocalRunStatus,
    duckdb_path: Path,
    fixture_results: tuple[ScenarioFixtureExecutionResult, ...] = (),
    function_results: tuple[FunctionExecutionResult, ...] = (),
    model_results: tuple[ModelExecutionResult, ...] = (),
    expected_results: tuple[ScenarioExpectedExpectationExecutionResult, ...] = (),
    assertion_results: tuple[ScenarioAssertionExpectationExecutionResult, ...] = (),
    failure: ScenarioFailureDetails | None = None,
) -> ScenarioRunResult:
    resolved_failure: ScenarioFailureDetails = (
        failure if failure is not None else ScenarioFailureDetails()
    )
    result: ScenarioRunResult = ScenarioRunResult(
        scenario_name=scenario_plan.name,
        status=ExecutionStatus.SUCCESS,
        local_status=local_status,
        retained=True,
        local_duckdb_path=duckdb_path,
        local_execution_plan=scenario_plan,
        relation_map=None,
        fixture_results=fixture_results,
        function_results=function_results,
        model_results=model_results,
        expected_results=expected_results,
        assertion_results=assertion_results,
    )
    if local_status == ScenarioLocalRunStatus.PASS:
        return result
    failed: ScenarioRunResult = failed_result(
        result,
        reason=resolved_failure.error_message,
        code=resolved_failure.error_code,
        error_help=resolved_failure.error_help,
    )
    return _with_local_refusal(failed) if local_status == ScenarioLocalRunStatus.ERROR else failed


def _with_local_refusal(result: ScenarioRunResult) -> ScenarioRunResult:
    """`result` as a refusal when a SQLBabel guard or DuckDB internal error failed it locally."""

    messages: list[str] = [
        message
        for step in (
            result,
            *result.fixture_results,
            *result.function_results,
            *result.model_results,
            *result.expected_results,
            *result.assertion_results,
        )
        if (message := getattr(step, "error_message", None)) is not None
    ]
    for message in messages:
        refused: LocalRunRefusedError | None = local_failure_refusal(message)
        if refused is None:
            continue
        return failed_result(
            result,
            reason=refused.message,
            code=CANNOT_RUN_LOCALLY_CODE,
            error_help=_CANNOT_RUN_LOCALLY_HELP,
            local_refusal={
                "test": result.scenario_name,
                "category": refused.category,
                "construct": refused.construct,
                "reason": refused.message,
            },
        )
    return result


def _run_refusal(*, name: str, error: Exception) -> dict[str, str] | None:
    """A refusal only the run finds, such as SQL bound to its window; preflight reports the rest."""

    if not isinstance(error, LocalRunRefusedError):
        return None
    return {
        "test": name,
        "category": error.category,
        "construct": error.construct,
        "reason": str(error),
    }


def _local_target(table_name: str) -> CompiledRelationLocation:
    return CompiledRelationLocation(
        database=None,
        schema=None,
        name=table_name,
        qualified_name=None,
    )


def _target_replacements(*, target: CompiledRelationLocation, local_name: str) -> dict[str, str]:
    return {original: local_name for original in _target_name_variants(target)}


def _target_name_variants(target: CompiledRelationLocation) -> tuple[str, ...]:
    values: list[str] = [target.name, f'"{target.name}"']
    if target.qualified_name is not None:
        values.append(target.qualified_name)
        values.append(f'"{target.qualified_name}"')
    if target.schema is not None:
        values.append(f"{target.schema}.{target.name}")
        values.append(f'"{target.schema}"."{target.name}"')
    if target.database is not None and target.schema is not None:
        values.append(f"{target.database}.{target.schema}.{target.name}")
        values.append(f'"{target.database}"."{target.schema}"."{target.name}"')
    return tuple(dict.fromkeys(values))


def _with_local_model_error_codes(
    results: tuple[ModelExecutionResult, ...],
) -> tuple[ModelExecutionResult, ...]:
    return tuple(
        failed_result(
            result,
            reason=(
                f"local model '{result.model_name}' failed: {result.error_message}"
                if result.error_message is not None
                else f"local model '{result.model_name}' failed"
            ),
            code=SCENARIO_LOCAL_MODEL_FAILED,
            error_help=result.error_help or "Inspect the retained local DuckDB database.",
        )
        if result.status == ExecutionStatus.FAILED
        else result
        for result in results
    )


def _with_local_expected_check_error_codes(
    results: tuple[ScenarioExpectedExpectationExecutionResult, ...],
) -> tuple[ScenarioExpectedExpectationExecutionResult, ...]:
    return tuple(
        replace(
            result,
            error_code=SCENARIO_LOCAL_MODEL_FAILED,
            error_help="Inspect the retained local DuckDB database and local SQL.",
        )
        if result.error_code == SCENARIO_EXEC_EXPECTED_ERRORED
        else result
        for result in results
    )


def _with_local_assertion_check_error_codes(
    results: tuple[ScenarioAssertionExpectationExecutionResult, ...],
) -> tuple[ScenarioAssertionExpectationExecutionResult, ...]:
    return tuple(
        replace(
            result,
            error_code=SCENARIO_LOCAL_MODEL_FAILED,
            error_help="Inspect the retained local DuckDB database and local SQL.",
        )
        if result.error_code == SCENARIO_EXEC_ASSERTION_ERRORED
        else result
        for result in results
    )


def _has_failed(results: tuple[object, ...]) -> bool:
    return any(getattr(result, "status", None) == ExecutionStatus.FAILED for result in results)


def _has_local_check_error(results: tuple[object, ...]) -> bool:
    return any(
        getattr(result, "error_code", None)
        not in (None, SCENARIO_EXEC_EXPECTED_FAILED, SCENARIO_EXEC_ASSERTION_FAILED)
        for result in results
        if getattr(result, "status", None) == ExecutionStatus.FAILED
    )


def _remove_local_duckdb_files(duckdb_path: Path) -> None:
    duckdb_path.unlink(missing_ok=True)
    duckdb_path.with_name(f"{duckdb_path.name}.wal").unlink(missing_ok=True)
