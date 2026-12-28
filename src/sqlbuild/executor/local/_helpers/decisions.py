"""Each unit test's decision: local when DuckDB can run it, else the warehouse and why."""

from __future__ import annotations

import itertools
import json
import sys
from collections.abc import Mapping, Sequence
from dataclasses import asdict, replace
from functools import cache
from importlib.metadata import PackageNotFoundError, version
from importlib.util import find_spec
from pathlib import Path
from typing import Any

from packaging.requirements import InvalidRequirement, Requirement
from packaging.version import InvalidVersion, Version

from sqlbuild._native import (
    CompiledResourceType,
    Dialect,
    SqlTestPlanEntry,
    render_sql_test_comparison_segments,
    resolve_table_function_references,
    resolve_udf_references,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.compiler.compile.types import FunctionLanguage
from sqlbuild.executor.local._helpers.conversion import (
    check_all,
    converted_function,
    local_check,
    use_conversion_cache,
    use_local_inputs,
    warehouse_relations,
)
from sqlbuild.executor.local._helpers.local_inputs import local_inputs
from sqlbuild.executor.local._helpers.positions import placed_refusal
from sqlbuild.executor.local._helpers.schema import (
    called_functions,
    function_name,
    project_schema,
    python_functions,
    reads_no_table,
    sql_functions,
)
from sqlbuild.executor.local._helpers.seeds import local_seed_cast
from sqlbuild.executor.local._helpers.session import session_time_zone
from sqlbuild.executor.local.constants import (
    CONVERSION_CACHE_DIR,
    CONVERTED_DIALECT,
    DIALECT_REASON_CATEGORY,
    FUNCTION_REASON_CATEGORY,
    LOCAL_DIALECT,
    RELATION_REASON_CATEGORY,
    RUN_ON_LOCAL,
    RUN_ON_WAREHOUSE,
    UNMOCKED_RELATION_HELP,
)
from sqlbuild.executor.local.models import (
    ConvertedFunctionSql,
    ConvertedSql,
    DecisionContext,
    LocalRefusal,
    LocalSeed,
    LocalSeedCast,
    LocalSqlCheck,
    RunOnDecision,
    Segment,
    TestSources,
)


def decision_context(
    *,
    project: Any,
    test_entries: Sequence[SqlTestPlanEntry],
    adapter: BaseAdapter,
    run_on: str,
    location: tuple[Path, Mapping[str, str]],
    local_test_allow: Mapping[str, bool],
) -> DecisionContext:
    """The project's functions and schema, and every convertible test's SQL, converted up front."""

    dialect: str | None = adapter.sql_analysis_dialect()
    context: DecisionContext = DecisionContext(
        project=project,
        dialect=dialect,
        run_on=run_on,
        set_difference_operator=adapter.render_set_difference_operator(),
        functions={function.name: function for function in getattr(project, "functions", ())},
        schema={},
        time_zone=session_time_zone(project),
        rendered={},
        project_dir=location[0],
        compiled_paths=location[1],
        python_functions=frozenset(
            function.name for function in python_functions(getattr(project, "functions", ()))
        ),
    )
    if run_on == RUN_ON_WAREHOUSE or dialect not in (CONVERTED_DIALECT, LOCAL_DIALECT):
        return context
    use_conversion_cache(location[0] / CONVERSION_CACHE_DIR)
    use_local_inputs(
        local_inputs(
            project_dir=location[0],
            allow=local_test_allow,
        )
    )
    if dialect == CONVERTED_DIALECT:
        context = replace(
            context,
            schema=project_schema(project),
            function_bodies=_function_bodies(project=project, adapter=adapter),
        )
    rendered: dict[str, tuple[str, list[tuple[int, int, str]]]] = {
        entry.name: _rendered(entry=entry, context=context)
        for entry in test_entries
        if not _blocking_functions(entry=entry, context=context)
    }
    _ = check_all(
        sqls=[sql for sql, _segments in rendered.values()],
        schema=context.schema,
        time_zone=context.time_zone,
        convert=dialect == CONVERTED_DIALECT,
    )
    return replace(context, rendered=rendered)


def _function_bodies(*, project: Any, adapter: BaseAdapter) -> dict[str, str]:
    """Each locally run SQL function's body, its calls naming the functions they call, as built."""

    functions: tuple[Any, ...] = tuple(getattr(project, "functions", ()))
    locations: dict[str, Any] = {function.name: function.destination for function in functions}
    dialect: Dialect = Dialect(adapter)
    return {
        function.name: resolve_table_function_references(
            query_sql=resolve_udf_references(
                query_sql=function.body_sql, function_locations=locations, dialect=dialect
            ),
            function_locations=locations,
            dialect=dialect,
        )
        for function in sql_functions(functions)
    }


def decide_each(
    *, context: DecisionContext, test_entries: Sequence[SqlTestPlanEntry]
) -> tuple[RunOnDecision, ...]:
    """Every test's decision from its checked SQL: converted, and bound in an empty DuckDB."""

    return tuple(_decision(entry=entry, context=context) for entry in test_entries)


def decisions_json(decisions: Sequence[RunOnDecision]) -> str:
    """The decisions as the JSON the test command reads."""

    return json.dumps({"decisions": [_decision_payload(decision) for decision in decisions]})


def _decision(*, entry: SqlTestPlanEntry, context: DecisionContext) -> RunOnDecision:
    if context.run_on == RUN_ON_WAREHOUSE:
        return RunOnDecision(name=entry.name, run_on=RUN_ON_WAREHOUSE)
    blocking: list[LocalRefusal] = _blocking_functions(entry=entry, context=context)
    if blocking:
        return RunOnDecision(name=entry.name, run_on=RUN_ON_WAREHOUSE, refusals=tuple(blocking))
    if context.dialect == LOCAL_DIALECT:
        sql: str = context.rendered[entry.name][0]
        missing: str | None = local_check(
            sql=sql, schema=None, time_zone=context.time_zone, path="", convert=False
        ).missing
        return _bound_decision(name=entry.name, missing=missing)
    if context.dialect != CONVERTED_DIALECT:
        return _dialect_decision(name=entry.name, dialect=context.dialect)
    return _converted_decision(entry=entry, context=context)


def _blocking_functions(*, entry: SqlTestPlanEntry, context: DecisionContext) -> list[LocalRefusal]:
    """Why each called function cannot run in DuckDB: no copy there, or a missing package."""

    refusals: list[LocalRefusal] = []
    for key in entry.function_deps:
        function: Any = context.functions.get(key.name)
        if context.dialect == CONVERTED_DIALECT and function is not None:
            reason: str | None = _converted_function_mismatch(
                function=function, context=context, calling=frozenset()
            )
            if reason is not None:
                refusals.append(_function_refusal(function=key.name, reason=reason))
            continue
        if context.dialect != LOCAL_DIALECT or function is None or function.references:
            refusals.append(
                _function_refusal(
                    function=key.name, reason="whose temporary copy needs the warehouse"
                )
            )
    return refusals


def _converted_function_mismatch(
    *, function: Any, context: DecisionContext, calling: frozenset[str]
) -> str | None:
    """Why a function can't run in DuckDB: a SQL one's body must read no table and convert."""

    if function.name in context.python_functions:
        return python_function_mismatch(function)
    if function.language != FunctionLanguage.SQL or not reads_no_table(function):
        return "whose temporary copy needs the warehouse"
    copy: ConvertedFunctionSql = converted_function(
        name=function_name(function),
        body=context.function_bodies[function.name],
        schema=context.schema,
        time_zone=context.time_zone,
    )
    if not copy.statements:
        return (
            f"whose body in {Path(function.relative_path).as_posix()} SQLBabel cannot convert: "
            f"{copy.code or 'refused'}: {copy.reason}"
        )
    for callee_name in called_functions(function):
        callee: Any = context.functions.get(callee_name)
        if callee is None or callee_name in calling:
            continue
        if callee_name in context.python_functions:
            return f"which calls Python function {callee_name}, which a DuckDB macro cannot call"
        reason: str | None = _converted_function_mismatch(
            function=callee, context=context, calling=calling | {function.name}
        )
        if reason is not None:
            return f"which calls function {callee_name}, {reason}"
    return None


def python_function_mismatch(function: Any) -> str | None:
    """Why a Python function can't run in this Python's DuckDB: its runtime, a package or numpy."""

    return (
        _runtime_mismatch(function.runtime_version)
        or _package_mismatch(tuple(function.packages))
        or _registration_mismatch()
    )


@cache
def _registration_mismatch() -> str | None:
    """Why DuckDB can't register Python functions here: it needs numpy, which isn't installed."""

    if find_spec("numpy") is not None:
        return None
    return "which DuckDB registers only with numpy, not installed where the tests run"


def _runtime_mismatch(runtime_version: str | None) -> str | None:
    """Why a Python function declaring another Python than this one's can't run here, or None."""

    local: str = f"{sys.version_info.major}.{sys.version_info.minor}"
    if runtime_version is None or runtime_version.strip() == local:
        return None
    return f"whose runtime version {runtime_version} is not the Python {local} the tests run on"


@cache
def _package_mismatch(packages: tuple[str, ...]) -> str | None:
    """Why a Python function's packages keep it off this Python: one missing or off its pin."""

    for package in packages:
        try:
            requirement: Requirement = Requirement(package)
        except InvalidRequirement:
            return f"whose package {package} is not a requirement the tests can check"
        try:
            installed: str | None = version(requirement.name)
        except PackageNotFoundError:
            return f"whose package {requirement.name} is not installed where the tests run"
        try:
            parsed: Version = Version(installed or "")
        except InvalidVersion:
            return f"whose package {requirement.name} has no version the tests can check"
        if not requirement.specifier.contains(parsed, prereleases=True):
            return (
                f"whose package {package} does not match {requirement.name} {installed}, "
                "installed where the tests run"
            )
    return None


def _rendered(
    *, entry: SqlTestPlanEntry, context: DecisionContext
) -> tuple[str, list[tuple[int, int, str]]]:
    return render_sql_test_comparison_segments(
        entry,
        set_difference_operator=context.set_difference_operator,
        sql_analysis_dialect=context.dialect,
    )


def _function_refusal(*, function: str, reason: str) -> LocalRefusal:
    return LocalRefusal(
        category=FUNCTION_REASON_CATEGORY,
        construct=function,
        reason=f"the test calls project function {function}, {reason}",
    )


def _dialect_decision(*, name: str, dialect: str | None) -> RunOnDecision:
    return RunOnDecision(
        name=name,
        run_on=RUN_ON_WAREHOUSE,
        refusals=(
            LocalRefusal(
                category=DIALECT_REASON_CATEGORY,
                construct=str(dialect),
                reason=f"SQLBabel converts Snowflake SQL only, not {dialect}",
            ),
        ),
    )


def _converted_decision(*, entry: SqlTestPlanEntry, context: DecisionContext) -> RunOnDecision:
    sql: str = context.rendered[entry.name][0]
    check: LocalSqlCheck = local_check(
        sql=sql,
        schema=context.schema,
        time_zone=context.time_zone,
        path=context.compiled_paths.get(entry.name, ""),
    )
    conversion: ConvertedSql | None = check.conversion
    if conversion is None:
        return _bound_decision(name=entry.name, missing=check.missing)
    if conversion.converted:
        return replace(
            _relations_decision(
                name=entry.name,
                relations=warehouse_relations(
                    sql=sql, schema=context.schema, conversion=conversion
                ),
            ),
            relied_on=conversion.relied_on,
        )
    sources: TestSources = _test_sources(entry=entry, context=context)
    seed_refusals: dict[str, tuple[LocalRefusal, ...]] = _seed_file_refusals(
        entry=entry, context=context
    )
    refused_origins: frozenset[str] = frozenset(f"seed '{name}'" for name in seed_refusals)
    refused_mocks: tuple[Segment, ...] = tuple(
        segment for segment in sources.segments if segment.origin in refused_origins
    )
    return RunOnDecision(
        name=entry.name,
        run_on=RUN_ON_WAREHOUSE,
        refusals=(
            *itertools.chain.from_iterable(seed_refusals.values()),
            *(
                placed_refusal(refusal=refusal, sources=sources)
                for refusal in conversion.refusals
                if not _starts_within(refusal=refusal, segments=refused_mocks)
            ),
        ),
    )


def _starts_within(*, refusal: Mapping[str, Any], segments: Sequence[Segment]) -> bool:
    """Whether the refused text starts in one of `segments`, mocks a seed refusal already names."""

    span: Mapping[str, int] | None = refusal.get("span")
    return span is not None and any(
        segment.start <= int(span["start"]) < segment.end for segment in segments
    )


def _seed_file_refusals(
    *, entry: SqlTestPlanEntry, context: DecisionContext
) -> dict[str, tuple[LocalRefusal, ...]]:
    """Why each seed the test reads from its file, unmocked, can't load into DuckDB, by seed."""

    chain: frozenset[str] = frozenset(step.model_name for step in entry.chain)
    read: set[str] = set()
    for model in getattr(context.project, "models", ()):
        if model.name in chain:
            read.update(
                dep.name for dep in model.deps if dep.resource_type == CompiledResourceType.SEED
            )
    read -= set(entry.mock_seed_names)
    refusals: dict[str, tuple[LocalRefusal, ...]] = {}
    for seed in getattr(context.project, "seeds", ()):
        if seed.name not in read:
            continue
        cast: LocalSeedCast | tuple[LocalRefusal, ...] = local_seed_cast(
            seed=LocalSeed(
                name=seed.name,
                file_path=seed.seed_file.file_path,
                path=seed.seed_file.relative_path.as_posix(),
                columns=tuple((column.name, column.type) for column in seed.schema_entry.columns),
                csv_settings=seed.schema_entry.csv_settings,
            ),
            text_table=f"{seed.name}__text",
            dialect=context.dialect,
            time_zone=context.time_zone,
            help=f"give the test rows for it in a `__seed__{seed.name}` CTE",
        )
        if not isinstance(cast, LocalSeedCast):
            refusals[seed.name] = cast
    return refusals


def _test_sources(*, entry: SqlTestPlanEntry, context: DecisionContext) -> TestSources:
    """What the test's comparison SQL was built from, to place refusals back in those files."""

    sql, segments = context.rendered[entry.name]
    test_path, test_text = _test_file(entry=entry, project_dir=context.project_dir)
    return TestSources(
        sql=sql,
        segments=tuple(
            Segment(start=start, end=end, origin=origin) for start, end, origin in segments
        ),
        test_path=test_path,
        test_text=test_text,
        mocked_models=frozenset(entry.mock_ref_names),
        models={model.name: model for model in getattr(context.project, "models", ())},
        chain_sql={step.model_name: step.resolved_sql for step in entry.chain},
        dialect=CONVERTED_DIALECT,
        macros=getattr(context.project, "loaded_macros", None) or {},
    )


def _test_file(*, entry: SqlTestPlanEntry, project_dir: Path) -> tuple[str | None, str | None]:
    """The test file's project-relative path and text, when it can be read."""

    if entry.source_path is None:
        return None, None
    source: Path = Path(entry.source_path)
    absolute: Path = source if source.is_absolute() else project_dir / source
    relative: str = (
        absolute.relative_to(project_dir).as_posix()
        if absolute.is_relative_to(project_dir)
        else absolute.as_posix()
    )
    try:
        return relative, absolute.read_text(encoding="utf-8")
    except OSError:
        return relative, None


def _bound_decision(*, name: str, missing: str | None) -> RunOnDecision:
    """Local, unless the test reads a relation only the warehouse has."""

    return _relations_decision(name=name, relations=() if missing is None else (missing,))


def _relations_decision(*, name: str, relations: Sequence[str]) -> RunOnDecision:
    """Local, unless the test reads relations only the warehouse has: one refusal for each."""

    if not relations:
        return RunOnDecision(name=name, run_on=RUN_ON_LOCAL)
    return RunOnDecision(
        name=name,
        run_on=RUN_ON_WAREHOUSE,
        refusals=tuple(
            LocalRefusal(
                category=RELATION_REASON_CATEGORY,
                construct=relation,
                reason=f"the test reads {relation}, which only the warehouse has",
                help=UNMOCKED_RELATION_HELP,
            )
            for relation in relations
        ),
    )


def _decision_payload(decision: RunOnDecision) -> dict[str, Any]:
    return {
        "name": decision.name,
        "run_on": decision.run_on,
        "reason": decision.reason,
        "refusals": [_refusal_payload(refusal) for refusal in decision.refusals],
        "relied_on": list(decision.relied_on),
    }


def _refusal_payload(refusal: LocalRefusal) -> dict[str, Any]:
    return {**asdict(refusal), "title": refusal.title}
