"""The native model analysis session equals Python's model analysis on generated projects."""

from __future__ import annotations

import logging
import random
import shutil
from itertools import product
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

from sqlbuild._native import (
    ColumnLineageMode,
    assemble_project,
)
from sqlbuild.adapter.contract.models import ExpressionInferenceProfile
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.motherduck.classes.motherduck_adapter import MotherDuckAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.sqlite.classes.sqlite_adapter import SqliteAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.compiler.compile.types import CompiledProjectView
from tests.integration.src.sqlbuild.compiler.analysis_session._test_types import (
    AdapterRuleCallbackTestCase,
    AdapterWaveTestCase,
    CyclicAnalysisTestCase,
    CyclicCompileTestCase,
    GeneratedAnalysisTestCase,
    SharedAnalysisTestCase,
    SourceTypesTestCase,
    StandalonePivotProofTestCase,
)
from tests.integration.src.sqlbuild.compiler.analysis_session.helpers import (
    ADAPTER_RULE_MODELS,
    NativeAnalysisRuns,
    NativePivotProofs,
    RecordingNullabilityRule,
    adapter_rule_project,
    analyse_natively,
    compile_inputs,
    compiled_project_view,
    custom_nullability_rule,
    first_model_types,
    generated_analysis_files,
    native_pivot_proofs,
    pivot_project_files,
    shared_analysis_files,
)
from tests.integration.src.sqlbuild.compiler.helpers import (
    golden_differences,
    golden_name,
    mismatches,
    read_golden,
)

if TYPE_CHECKING:
    from sqlbuild._native import CompileInputsView

_DIALECT_PROFILES: tuple[ExpressionInferenceProfile, ...] = tuple(
    ExpressionInferenceProfile(sql_analysis_dialect=dialect)
    for dialect in ("duckdb", "postgres", "snowflake", "bigquery")
)
_ADAPTER_PROFILES: tuple[ExpressionInferenceProfile, ...] = (
    SnowflakeAdapter().expression_inference_profile(),
    DuckDbAdapter().expression_inference_profile(),
)
_CUSTOM_RULE_PROFILES: tuple[ExpressionInferenceProfile, ...] = (
    ExpressionInferenceProfile(
        sql_analysis_dialect="duckdb",
        function_nullability_rules={
            **DuckDbAdapter().expression_inference_profile().function_nullability_rules,
            "SUM": custom_nullability_rule,
            "COALESCE": custom_nullability_rule,
        },
    ),
)
_COMPILE_LOGGER: str = "sqlbuild.compile"
_UNAPPLIED_RULES_WARNING: str = (
    "Adapter 'duckdb' defines its own nullability rule for IFF, UPPER; native SQL analysis "
    "does not apply it, so these calls take the dialect's own nullability"
)
_CYCLIC_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "orders_cycle"\nadapter = "duckdb"\n',
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n    columns:\n"
        "      - name: order_id\n        type: INTEGER\n"
        "      - name: amount\n        type: DOUBLE\n"
    ),
    "sql/models/orders.sql": (
        'MODEL (description "Orders");\n\nSELECT o.order_id, o.amount, r.refund\n'
        'FROM __source("raw_orders") AS o\n'
        'LEFT JOIN __ref("returns") AS r ON r.order_id = o.order_id\n'
    ),
    "sql/models/returns.sql": (
        'MODEL (description "Returns");\n\n'
        'SELECT order_id, amount * -1 AS refund FROM __ref("orders")\n'
    ),
    "sql/models/order_summary.sql": (
        'MODEL (description "Summary");\n\nSELECT * FROM __ref("returns")\n'
    ),
    "sql/models/order_audit.sql": (
        'MODEL (description "Audit");\n\n'
        'SELECT order_id, missing_column FROM __ref("order_audit")\n'
    ),
}
_ORDERS_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "orders_cycle"\nadapter = "duckdb"\n',
    "sql/models/orders.sql": 'MODEL (description "Orders");\n\nSELECT order_id FROM __ref("returns")\n',
    "sql/models/returns.sql": 'MODEL (description "Returns");\n\nSELECT order_id FROM __ref("orders")\n',
}

_DECLARED_SOURCE_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "orders_sources"\nadapter = "duckdb"\n',
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n    columns:\n"
        "      - name: order_id\n        type: INTEGER\n"
        "      - name: amount\n        type: DOUBLE\n"
    ),
    "sql/models/orders.sql": (
        'MODEL (description "Orders");\n\n'
        'SELECT order_id, amount * -1 AS refund FROM __source("raw_orders")\n'
    ),
}
_EXPRESSION_SOURCE_PROJECT: dict[str, str] = _DECLARED_SOURCE_PROJECT | {
    "sql/sources/raw.yml": _DECLARED_SOURCE_PROJECT["sql/sources/raw.yml"].replace(
        "    columns:\n",
        "    expression: >-\n      (SELECT 1 AS order_id, CAST(5 AS DOUBLE) AS amount)\n"
        "    columns:\n",
    ),
}

_LOADED_ARRAY_SOURCE_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "scores"\nadapter = "duckdb"\n\n'
        '[connections.landing]\nkind = "filesystem"\nroot = "landing"\n'
    ),
    "sql/sources/shop.yml": (
        "load:\n  name: shop\n  kind: files\n  connection: landing\n"
        "  path: scores/\n  format: parquet\n  table_name: shop__scores\n"
        "sources:\n  - name: shop__scores\n    description: Scores.\n    columns:\n"
        "      - name: id\n        type: BIGINT\n"
        "      - name: scores\n        type: array(float)\n"
    ),
    "sql/models/scores.sql": (
        'MODEL (description "Scores");\n\nSELECT id, scores FROM __source("shop__scores")\n'
    ),
}
_SNOWFLAKE_LOADED_ARRAY_SOURCE_PROJECT: dict[str, str] = _LOADED_ARRAY_SOURCE_PROJECT | {
    "sqlbuild_project.toml": (
        'name = "scores"\nadapter = "snowflake"\n\n'
        '[connection]\naccount = "example"\nuser = "example"\ndatabase = "RAW"\nschema = "SHOP"\n\n'
        '[connections.landing]\nkind = "filesystem"\nroot = "landing"\n'
    ),
}
_LOADER_ARRAY_SOURCE_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "scores"\nadapter = "duckdb"\n',
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_scores\n    description: Scores.\n    managed: true\n"
        "    columns:\n      - name: id\n        type: BIGINT\n"
        "      - name: scores\n        type: array(float)\n"
    ),
    "python/nodes/loaders/raw_scores/loader.py": (
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='replace')\n"
        "def raw_scores(ctx):\n    '''Load the scores.'''\n    return None\n"
    ),
    "sql/models/scores.sql": (
        'MODEL (description "Scores");\n\nSELECT id, scores FROM __source("raw_scores")\n'
    ),
}
_SELF_MANAGED_ARRAY_SOURCE_PROJECT: dict[str, str] = _LOADER_ARRAY_SOURCE_PROJECT | {
    "python/nodes/loaders/raw_scores/loader.py": _LOADER_ARRAY_SOURCE_PROJECT[
        "python/nodes/loaders/raw_scores/loader.py"
    ].replace("@loader(write_strategy='replace')", "@loader()"),
}
_SNOWFLAKE_UNMANAGED_ARRAY_SOURCE_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": _SNOWFLAKE_LOADED_ARRAY_SOURCE_PROJECT["sqlbuild_project.toml"],
    "sql/sources/shop.yml": (
        "sources:\n  - name: shop__scores\n    description: Scores.\n    columns:\n"
        "      - name: id\n        type: BIGINT\n"
        "      - name: scores\n        type: array(float)\n"
    ),
    "sql/models/scores.sql": _LOADED_ARRAY_SOURCE_PROJECT["sql/models/scores.sql"],
}

_MIXED_CASE_SOURCE_PROJECT: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "customers"\nadapter = "duckdb"\n',
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_customers\n    description: Raw customers.\n"
        "    expression: >-\n      (SELECT 10 AS customer_id, 'Ada' AS Customer_Name)\n"
    ),
    "sql/models/customers.sql": (
        'MODEL (description "Customers");\n\nSELECT * FROM __source("raw_customers")\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        GeneratedAnalysisTestCase(
            description="stars, CTEs, CTE facts, set operations, untyped inputs, contracts, pivots",
            seed=20261008,
            count=6,
            model_count=24,
            inference_profiles=_DIALECT_PROFILES,
            extra_files={},
            lineage_mode=ColumnLineageMode.FAST,
            expected_minimum_native=500,
            expected_minimum_expression_shapes=40,
            expected_minimum_pivot_proofs=72,
            expected_minimum_proven_pivots=12,
            expected_minimum_native_enrichments=0,
        ),
        GeneratedAnalysisTestCase(
            description="rich lineage over untyped inputs, CTE facts and contracts",
            seed=20261008,
            count=6,
            model_count=24,
            inference_profiles=_DIALECT_PROFILES,
            extra_files={},
            lineage_mode=ColumnLineageMode.RICH,
            expected_minimum_native=500,
            expected_minimum_expression_shapes=40,
            expected_minimum_pivot_proofs=72,
            expected_minimum_proven_pivots=12,
            expected_minimum_native_enrichments=0,
        ),
        GeneratedAnalysisTestCase(
            description="snowflake and duckdb adapter rules, fast lineage",
            seed=20261010,
            count=3,
            model_count=24,
            inference_profiles=_ADAPTER_PROFILES,
            extra_files=ADAPTER_RULE_MODELS,
            lineage_mode=ColumnLineageMode.FAST,
            expected_minimum_native=200,
            expected_minimum_expression_shapes=15,
            expected_minimum_pivot_proofs=30,
            expected_minimum_proven_pivots=10,
            expected_minimum_native_enrichments=0,
        ),
        GeneratedAnalysisTestCase(
            description="snowflake and duckdb adapter rules, rich lineage",
            seed=20261010,
            count=3,
            model_count=24,
            inference_profiles=_ADAPTER_PROFILES,
            extra_files=ADAPTER_RULE_MODELS,
            lineage_mode=ColumnLineageMode.RICH,
            expected_minimum_native=190,
            expected_minimum_expression_shapes=15,
            expected_minimum_pivot_proofs=30,
            expected_minimum_proven_pivots=10,
            expected_minimum_native_enrichments=0,
        ),
        GeneratedAnalysisTestCase(
            description=(
                "a project-local adapter's own nullability rules, not called on a native route"
            ),
            seed=20261011,
            count=3,
            model_count=24,
            inference_profiles=_CUSTOM_RULE_PROFILES,
            extra_files=ADAPTER_RULE_MODELS,
            lineage_mode=ColumnLineageMode.FAST,
            expected_minimum_native=1,
            expected_minimum_expression_shapes=1,
            expected_minimum_pivot_proofs=1,
            expected_minimum_proven_pivots=1,
            expected_minimum_native_enrichments=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_generated_projects_when_analysing_natively_then_cached_and_proven_runs_agree(
    test_case: GeneratedAnalysisTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    rng: random.Random = random.Random(test_case.seed)
    runs: NativeAnalysisRuns = NativeAnalysisRuns()
    for index in range(test_case.count):
        draws: tuple[Any, ...] = rng.getstate()
        for profile_index, profile in enumerate(test_case.inference_profiles):
            rng.setstate(draws)
            files: dict[str, str] = {
                **generated_analysis_files(
                    rng=rng,
                    model_count=test_case.model_count,
                    dialect=profile.sql_analysis_dialect,
                ),
                **test_case.extra_files,
            }
            shutil.rmtree(tmp_path / f"project_{index}", ignore_errors=True)
            analyse_natively(
                inputs=compile_inputs(
                    project_dir=tmp_path / f"project_{index}",
                    files=files,
                    dialect=profile.sql_analysis_dialect,
                ),
                inference_profile=profile,
                lineage_mode=test_case.lineage_mode,
                runs=runs,
                cache_root=tmp_path / f"cache_{index}_{profile_index}",
            )

    assert (
        golden_differences(
            read_golden(golden_name("analysis_generated", test_case.description)), runs.golden
        )
        == []
    )
    assert mismatches(inputs=runs.names, expected=runs.uncached, actual=runs.cached) == []
    assert runs.analysed_models >= test_case.expected_minimum_native
    assert runs.expression_shapes >= test_case.expected_minimum_expression_shapes
    assert runs.pivot_proofs >= test_case.expected_minimum_pivot_proofs
    assert runs.standalone_proofs >= test_case.expected_minimum_pivot_proofs
    assert runs.session_proofs >= test_case.expected_minimum_pivot_proofs
    assert runs.proven_pivots >= test_case.expected_minimum_proven_pivots
    assert runs.native_enrichments >= test_case.expected_minimum_native_enrichments
    assert runs.native_column_values > 0


@pytest.mark.parametrize(
    "test_case",
    [
        AdapterWaveTestCase(
            description="BigQueryAdapter",
            profile=BigQueryAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="ClickHouseAdapter",
            profile=ClickHouseAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="DatabricksAdapter",
            profile=DatabricksAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="DuckDbAdapter",
            profile=DuckDbAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="MotherDuckAdapter",
            profile=MotherDuckAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="PostgresAdapter",
            profile=PostgresAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="SnowflakeAdapter",
            profile=SnowflakeAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="SqliteAdapter",
            profile=SqliteAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
        AdapterWaveTestCase(
            description="SqlServerAdapter",
            profile=SqlServerAdapter().expression_inference_profile(),
            expected_shared=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_shipped_adapter_when_analysing_equal_queries_then_its_session_wave_is_native(
    test_case: AdapterWaveTestCase, tmp_path: Path
) -> None:
    runs: NativeAnalysisRuns = NativeAnalysisRuns()
    analyse_natively(
        inputs=compile_inputs(
            project_dir=tmp_path / "project",
            files=shared_analysis_files(regions=("east", "west"), inexact_regions=()),
            dialect=test_case.profile.sql_analysis_dialect,
        ),
        inference_profile=test_case.profile,
        lineage_mode=ColumnLineageMode.FAST,
        runs=runs,
        cache_root=tmp_path / "cache",
    )

    assert runs.analysed_models > 0
    assert (
        sum(session.sharing[0] for session in runs.sessions),
        runs.native_enrichments,
    ) == (test_case.expected_shared, 0)


@pytest.mark.parametrize(
    "test_case",
    [
        SharedAnalysisTestCase(
            description=(
                "equal regional queries, missing-column readers and a unique summary, "
                "each analysed by a native wave"
            ),
            regions=("east", "west", "north", "south"),
            inexact_regions=("east", "west", "north"),
            dialects=("duckdb", "snowflake"),
            expected_analysed=24,
            expected_shared=0,
            expected_reanalysed=0,
            expected_unshared=24,
            expected_column_values=12,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_equal_model_queries_when_analysing_natively_then_each_is_analysed_and_runs_agree(
    test_case: SharedAnalysisTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str] = shared_analysis_files(
        regions=test_case.regions, inexact_regions=test_case.inexact_regions
    )
    runs: NativeAnalysisRuns = NativeAnalysisRuns()

    _ = [
        analyse_natively(
            inputs=compile_inputs(project_dir=tmp_path / "project", files=files, dialect=dialect),
            inference_profile=ExpressionInferenceProfile(sql_analysis_dialect=dialect),
            lineage_mode=ColumnLineageMode.FAST,
            runs=runs,
            cache_root=tmp_path / f"cache_{dialect}",
        )
        for dialect in test_case.dialects
    ]

    uncached: list[Any] = runs.sessions
    shared: int = sum(session.sharing[0] for session in uncached)

    assert (
        golden_differences(
            read_golden(golden_name("analysis_shared", test_case.description)), runs.golden
        )
        == []
    )
    assert mismatches(inputs=runs.names, expected=runs.uncached, actual=runs.cached) == []
    assert (
        runs.analysed_models,
        shared,
        sum(session.sharing[1] for session in uncached),
        runs.analysed_models - shared,
        runs.native_column_values,
    ) == (
        test_case.expected_analysed,
        test_case.expected_shared,
        test_case.expected_reanalysed,
        test_case.expected_unshared,
        test_case.expected_column_values,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CyclicAnalysisTestCase(
            description="a ref cycle, a model reading itself and a star consumer of the cycle",
            files=_CYCLIC_PROJECT,
            dialects=("duckdb", "snowflake"),
            lineage_modes=(ColumnLineageMode.FAST, ColumnLineageMode.RICH),
            expected_analysed=16,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cyclic_models_when_analysing_natively_then_session_answers_and_cached_runs_agree(
    test_case: CyclicAnalysisTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    runs: NativeAnalysisRuns = NativeAnalysisRuns()

    _ = [
        analyse_natively(
            inputs=compile_inputs(
                project_dir=tmp_path / "project", files=test_case.files, dialect=dialect
            ),
            inference_profile=ExpressionInferenceProfile(sql_analysis_dialect=dialect),
            lineage_mode=lineage_mode,
            runs=runs,
            cache_root=tmp_path / f"cache_{dialect}_{lineage_mode.value}",
        )
        for dialect, lineage_mode in product(test_case.dialects, test_case.lineage_modes)
    ]

    assert (
        golden_differences(
            read_golden(golden_name("analysis_cyclic", test_case.description)), runs.golden
        )
        == []
    )
    assert mismatches(inputs=runs.names, expected=runs.uncached, actual=runs.cached) == []
    assert (
        runs.analysed_models,
        len(runs.sessions),
        None in runs.sessions,
    ) == (
        test_case.expected_analysed,
        len(test_case.dialects) * len(test_case.lineage_modes),
        False,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SourceTypesTestCase(
            description="a source with its expression types the columns read from it",
            files=_EXPRESSION_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("order_id", "INTEGER"), ("refund", "DOUBLE")),
        ),
        SourceTypesTestCase(
            description="a source's declared types type the columns read from it",
            files=_DECLARED_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("order_id", "INTEGER"), ("refund", "DOUBLE")),
        ),
        SourceTypesTestCase(
            description="a source's declared types type its reads in fast lineage too",
            files=_DECLARED_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.FAST,
            expected_types=(("order_id", "INTEGER"), ("refund", "DOUBLE")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_typed_source_when_analysing_natively_then_its_columns_are_typed(
    test_case: SourceTypesTestCase, tmp_path: Path
) -> None:
    assert (
        first_model_types(
            files=test_case.files,
            lineage_mode=test_case.lineage_mode,
            tmp_path=tmp_path,
            dialect=test_case.dialect,
        )
        == test_case.expected_types
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SourceTypesTestCase(
            description="a DuckDB load's logical array reads as the list SQLLoad creates",
            files=_LOADED_ARRAY_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("id", "BIGINT"), ("scores", "DOUBLE[]")),
        ),
        SourceTypesTestCase(
            description="a Snowflake load's logical array reads as the ARRAY SQLLoad creates",
            files=_SNOWFLAKE_LOADED_ARRAY_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("id", "BIGINT"), ("scores", "ARRAY")),
            dialect="snowflake",
            renderer_class=SnowflakeAdapter,
        ),
        SourceTypesTestCase(
            description="a writing @loader's logical array reads as the list SQLLoad creates",
            files=_LOADER_ARRAY_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("id", "BIGINT"), ("scores", "DOUBLE[]")),
        ),
        SourceTypesTestCase(
            description="a self-managed @loader's table is its own, so its column keeps the declared type",
            files=_SELF_MANAGED_ARRAY_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("id", "BIGINT"), ("scores", "array(float)")),
        ),
        SourceTypesTestCase(
            description="a source SQLLoad doesn't create keeps its declared type",
            files=_SNOWFLAKE_UNMANAGED_ARRAY_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.RICH,
            expected_types=(("id", "BIGINT"), ("scores", "array(float)")),
            dialect="snowflake",
            renderer_class=SnowflakeAdapter,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_loaded_array_source_when_analysing_then_its_column_has_the_type_sqlload_creates(
    test_case: SourceTypesTestCase, tmp_path: Path
) -> None:
    assert (
        first_model_types(
            files=test_case.files,
            lineage_mode=test_case.lineage_mode,
            tmp_path=tmp_path,
            dialect=test_case.dialect,
            renderer_class=test_case.renderer_class,
        )
        == test_case.expected_types
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SourceTypesTestCase(
            description="DuckDB keeps an expression source's unquoted alias as written",
            files=_MIXED_CASE_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.FAST,
            expected_types=(("customer_id", "INT"), ("Customer_Name", "TEXT")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_expression_source_with_mixed_case_alias_when_analysing_then_star_lists_engine_names(
    test_case: SourceTypesTestCase, tmp_path: Path
) -> None:
    assert (
        first_model_types(
            files=test_case.files,
            lineage_mode=test_case.lineage_mode,
            tmp_path=tmp_path,
            dialect=test_case.dialect,
        )
        == test_case.expected_types
    )


@pytest.mark.xfail(
    strict=True,
    reason=(
        "an expression source's shape keeps the alias's authored case and Polyglot's type "
        "names under PostgreSQL"
    ),
)
@pytest.mark.parametrize(
    "test_case",
    [
        SourceTypesTestCase(
            description="PostgreSQL folds an expression source's unquoted alias",
            files=_MIXED_CASE_SOURCE_PROJECT,
            lineage_mode=ColumnLineageMode.FAST,
            expected_types=(("customer_id", "INTEGER"), ("customer_name", "TEXT")),
            dialect="postgres",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_pending_postgres_expression_source_when_analysing_then_star_lists_engine_names(
    test_case: SourceTypesTestCase, tmp_path: Path
) -> None:
    assert (
        first_model_types(
            files=test_case.files,
            lineage_mode=test_case.lineage_mode,
            tmp_path=tmp_path,
            dialect=test_case.dialect,
        )
        == test_case.expected_types
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CyclicCompileTestCase(
            description="a ref cycle, a model reading itself and a star consumer of the cycle",
            files=_CYCLIC_PROJECT,
            expected_exit_code=1,
            expected_compiled=(
                "sql/models/order_audit.sql",
                "sql/models/order_summary.sql",
                "sql/models/orders.sql",
                "sql/models/returns.sql",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cyclic_project_when_compiling_then_native_output_is_complete_and_repeatable(
    test_case: CyclicCompileTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    native: tuple[int, object, object, dict[str, str]] = compiled_project_view(
        project_dir=tmp_path / "native" / "orders_cycle", files=test_case.files, capsys=capsys
    )

    repeated: tuple[int, object, object, dict[str, str]] = compiled_project_view(
        project_dir=tmp_path / "repeated" / "orders_cycle", files=test_case.files, capsys=capsys
    )

    assert native == repeated
    assert (native[0], tuple(native[3])) == (
        test_case.expected_exit_code,
        test_case.expected_compiled,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StandalonePivotProofTestCase(
            description="a selection that leaves the pivots out of model analysis",
            analysed_models=frozenset({"orders_list"}),
            expected_native_proofs=2,
            expected_session_proofs=2,
            expected_proven_by_model={
                "orders_list": None,
                "status_amounts": True,
                "status_passthrough": True,
            },
        ),
        StandalonePivotProofTestCase(
            description="no model analysis, so the proofs run without a session",
            analysed_models=frozenset(),
            expected_native_proofs=2,
            expected_session_proofs=0,
            expected_proven_by_model={
                "orders_list": None,
                "status_amounts": True,
                "status_passthrough": True,
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unanalysed_pivot_model_when_assembling_then_native_proves_it_without_the_wheel(
    test_case: StandalonePivotProofTestCase, tmp_path: Path
) -> None:
    inputs: CompileInputsView = compile_inputs(
        project_dir=tmp_path / "project", files=pivot_project_files()
    )
    _ = native_pivot_proofs()

    project: CompiledProjectView = assemble_project(
        inputs=inputs,
        inference_profile=ExpressionInferenceProfile(sql_analysis_dialect="duckdb"),
        analysis_model_names=test_case.analysed_models,
    )
    recorded: NativePivotProofs = native_pivot_proofs()

    assert (
        recorded.proofs,
        recorded.session_proofs,
        {
            model.name: getattr(model.dynamic_column_contract, "output_proven", None)
            for model in project.models
        },
    ) == (
        test_case.expected_native_proofs,
        test_case.expected_session_proofs,
        test_case.expected_proven_by_model,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        AdapterRuleCallbackTestCase(
            description="an adapter's own rule is not called on a native route, and compile says so",
            seed=20261012,
            model_count=6,
            raised=None,
            expected_warning=_UNAPPLIED_RULES_WARNING,
        ),
        AdapterRuleCallbackTestCase(
            description="a failing adapter rule is never reached on a native route",
            seed=20261012,
            model_count=6,
            raised=LookupError,
            expected_warning=_UNAPPLIED_RULES_WARNING,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_adapter_nullability_rule_when_analysing_natively_then_compile_warns_it_is_unapplied(
    test_case: AdapterRuleCallbackTestCase,
    tmp_path: Path,
    caplog: pytest.LogCaptureFixture,
) -> None:
    rule: RecordingNullabilityRule = RecordingNullabilityRule(raised=test_case.raised)
    inputs, profile = adapter_rule_project(test_case=test_case, rule=rule, tmp_path=tmp_path)

    with caplog.at_level(logging.WARNING, logger=_COMPILE_LOGGER):
        project: CompiledProjectView = assemble_project(inputs=inputs, inference_profile=profile)

    assert any(model.inferred_columns for model in project.models)
    assert rule.calls == []
    assert caplog.messages == [test_case.expected_warning]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
