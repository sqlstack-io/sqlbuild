"""SQL Server E2E coverage: models with reserved-word or quoted names build, comment and rebuild."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerQuotedModelNamesE2ETestCase,
    SqlServerReservedWordModelsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    run_sqb,
)

_RESERVED_WORD_MODELS: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/reserved_word_models"
_QUOTED_MODEL_NAMES: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/quoted_model_names"
_QUOTED_MODEL_NAME_FILES: tuple[str, ...] = (
    "sql/sources/raw.yml",
    "sql/models/large_orders.sql",
    "sql/models/order_totals.sql",
    "sql/models/quoted_quote_orders.sql",
    "sql/models/replaced_orders.sql",
)
_RESERVED_WORD_MODEL_FILES: tuple[str, ...] = (
    "sql/sources/raw.yml",
    "sql/models/inner.sql",
    "sql/models/order.sql",
    "sql/models/order_totals.sql",
    "sql/models/orders.sql",
    "sql/models/select.sql",
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerReservedWordModelsE2ETestCase(
            description="reserved-word tables, a described view and a merge build twice",
            expected_rows={
                "[inner]": ((1, Decimal("5.00")), (3, Decimal("7.50"))),
                "[order]": ((1,), (3,)),
                "[select]": ((1, Decimal("5.00")), (2, Decimal("0.00")), (3, Decimal("7.50"))),
                "[order_totals]": ((1, Decimal("5.00")), (3, Decimal("7.50"))),
            },
            expected_view_descriptions=(
                ("order", "Order ids, in a view named by a clause keyword."),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_models_named_after_reserved_words_when_building_twice_on_sqlserver_then_both_succeed(
    tmp_path: Path, test_case: SqlServerReservedWordModelsE2ETestCase
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="reserved_words")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE [{schema}].[raw_orders] (id INTEGER, amount DECIMAL(10, 2)); "
                f"INSERT INTO [{schema}].[raw_orders] VALUES (1, 5.00), (2, 0.00), (3, 7.50)"
            ),
            config=config,
        )
        repo_files: dict[str, str] = {
            path: (_RESERVED_WORD_MODELS / path)
            .read_text(encoding="utf-8")
            .replace("schema: main", f"schema: {schema}")
            for path in _RESERVED_WORD_MODEL_FILES
        }
        repo_files["sqlbuild_project.toml"] = build_sqlserver_project_toml(
            project_name="reserved_word_models", schema_name=schema, config=config
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path, project_name="reserved_word_models", repo_files=repo_files
        )

        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert first.returncode == 0, first.stdout + first.stderr
        assert second.returncode == 0, second.stdout + second.stderr
        for relation, rows in test_case.expected_rows.items():
            assert (
                fetch_sqlserver_rows(
                    sql=f"SELECT * FROM [{schema}].{relation} ORDER BY 1", config=config
                )
                == rows
            ), relation
        assert (
            fetch_sqlserver_rows(
                sql=(
                    "SELECT o.name, CAST(p.value AS NVARCHAR(4000)) FROM sys.extended_properties "
                    "AS p JOIN sys.objects AS o ON o.object_id = p.major_id "
                    "WHERE p.class = 1 AND p.minor_id = 0 AND p.name = N'MS_Description' "
                    f"AND o.type = 'V' AND o.schema_id = SCHEMA_ID(N'{schema}') ORDER BY o.name"
                ),
                config=config,
            )
            == test_case.expected_view_descriptions
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerQuotedModelNamesE2ETestCase(
            description="spaced, mixed-case and quote-holding names rebuild and fully refresh",
            expected_rows={
                '"large orders"': ((3, Decimal("7.50")), (4, Decimal("9.00"))),
                '"Replaced"': (
                    (1, Decimal("5.00")),
                    (2, Decimal("0.00")),
                    (3, Decimal("7.50")),
                    (4, Decimal("9.00")),
                ),
                '"the ""best"" orders"': (
                    (1, Decimal("5.00")),
                    (2, Decimal("0.00")),
                    (3, Decimal("7.50")),
                    (4, Decimal("9.00")),
                ),
                "order_totals": ((3, Decimal("7.50")), (4, Decimal("9.00"))),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_quoted_model_names_when_rebuilding_on_sqlserver_then_rows_match(
    tmp_path: Path, test_case: SqlServerQuotedModelNamesE2ETestCase
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="quoted_names")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    try:
        execute_sqlserver_sql(
            sql=(
                f"CREATE TABLE [{schema}].[raw_orders] (id INTEGER, amount DECIMAL(10, 2)); "
                f"INSERT INTO [{schema}].[raw_orders] VALUES (1, 5.00), (2, 0.00), (3, 7.50)"
            ),
            config=config,
        )
        repo_files: dict[str, str] = {
            path: (_QUOTED_MODEL_NAMES / path)
            .read_text(encoding="utf-8")
            .replace("schema: main", f"schema: {schema}")
            for path in _QUOTED_MODEL_NAME_FILES
        }
        repo_files["sqlbuild_project.toml"] = build_sqlserver_project_toml(
            project_name="quoted_model_names", schema_name=schema, config=config
        )
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path, project_name="quoted_model_names", repo_files=repo_files
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        execute_sqlserver_sql(
            sql=f"INSERT INTO [{schema}].[raw_orders] VALUES (4, 9.00)", config=config
        )

        for command in (("--no-color", "build"), ("--no-color", "build", "--full-refresh")):
            rebuild: subprocess.CompletedProcess[str] = run_sqb(
                command=command, project_dir=project_dir
            )

            assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
            for relation, rows in test_case.expected_rows.items():
                assert (
                    fetch_sqlserver_rows(
                        sql=f"SELECT * FROM [{schema}].{relation} ORDER BY 1", config=config
                    )
                    == rows
                ), (command, relation)
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
