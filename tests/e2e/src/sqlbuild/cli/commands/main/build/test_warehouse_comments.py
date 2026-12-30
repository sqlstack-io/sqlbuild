"""E2E tests for the table and column comments a build writes from descriptions."""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    EnvironmentDescriptionE2ETestCase,
    KeptCommentsE2ETestCase,
    LiteralTemplateE2ETestCase,
    OpenOutputColumnsE2ETestCase,
    OpenOutputMissingColumnE2ETestCase,
    PartialColumnsCommentsE2ETestCase,
    UndescribedModelE2ETestCase,
    VariableLiteralTemplateE2ETestCase,
    WarehouseCommentsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    build_succeeds,
    commented_incremental_sql,
    comments_project,
    described_templates_project,
    duckdb_relation_comments,
    undescribed_model_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, run_sqb

_PARTIAL_COLUMNS_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/duckdb_partial_column_comments"
)
_OPEN_OUTPUT_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/duckdb_open_output_declared_columns"
)


@pytest.mark.parametrize(
    "test_case",
    [
        UndescribedModelE2ETestCase(
            description="descriptions required by default fail the undescribed model with P010",
            settings="",
            extra_files={},
            expected_output="model 'bare' has no description",
        ),
        UndescribedModelE2ETestCase(
            description="descriptions not required still refuse an empty one with P010",
            settings="\n[settings]\nrequire_descriptions = false\n",
            extra_files={
                "sql/functions/sql/plus_one.sql": (
                    'FUNCTION (description "", arguments (x BIGINT), returns BIGINT);\n\nx + 1\n'
                )
            },
            expected_output="function 'plus_one' has an empty description",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_missing_or_empty_description_when_building_then_p010_refuses_it(
    test_case: UndescribedModelE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = undescribed_model_project(
        tmp_path, test_case.settings, test_case.extra_files
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    assert test_case.expected_output in output


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseCommentsE2ETestCase(
            description="descriptions not required build the undescribed model with no comment",
            settings="\n[settings]\nrequire_descriptions = false\n",
            expected_comments={"named": "Named."},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_descriptions_not_required_when_building_then_undescribed_model_gets_no_comment(
    test_case: WarehouseCommentsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = undescribed_model_project(tmp_path, test_case.settings, {})

    build_succeeds(project_dir)

    assert duckdb_relation_comments(project_dir) == test_case.expected_comments


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseCommentsE2ETestCase(
            description="every described relation and column carries its description",
            settings="",
            expected_comments={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders as a table.",
                "orders_incremental": "Orders kept incrementally.",
                "orders_incremental.id": "Incremental id.",
                "orders_incremental.amount": "Amount in cents.",
            },
        ),
        WarehouseCommentsE2ETestCase(
            description="comments turned off write none",
            settings="\n[settings]\nwarehouse_comments = false\n",
            expected_comments={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_descriptions_when_building_then_relations_carry_them_as_comments(
    test_case: WarehouseCommentsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = comments_project(tmp_path, test_case.settings)

    build_succeeds(project_dir)

    assert duckdb_relation_comments(project_dir) == test_case.expected_comments


@pytest.mark.parametrize(
    "test_case",
    [
        KeptCommentsE2ETestCase(
            description="an unchanged build keeps a hand-set comment; an edit replaces all",
            edited_description="Orders, appended.",
            expected_unchanged_note="Set elsewhere.",
            expected_edited={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders as a table.",
                "orders_incremental": "Orders, appended.",
                "orders_incremental.amount": "Amount in cents.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_kept_incremental_when_descriptions_change_then_only_changes_are_written(
    test_case: KeptCommentsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = comments_project(tmp_path, "")
    build_succeeds(project_dir)
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(project_dir / "warehouse.duckdb"))
    connection.execute("COMMENT ON COLUMN orders_incremental.id IS 'Set elsewhere.'")
    connection.close()

    build_succeeds(project_dir)
    unchanged: dict[str, object] = duckdb_relation_comments(project_dir)
    (project_dir / "sql/models/orders_incremental.sql").write_text(
        commented_incremental_sql(test_case.edited_description, "")
    )
    build_succeeds(project_dir)

    assert unchanged["orders_incremental.id"] == test_case.expected_unchanged_note
    assert duckdb_relation_comments(project_dir) == test_case.expected_edited


@pytest.mark.parametrize(
    "test_case",
    [
        LiteralTemplateE2ETestCase(
            description="each $${...} stays the literal ${...} through every expansion pass",
            model_settings=(
                'description "Orders for ${CTX:model.name}, priced in ${currency},'
                ' written $${currency}.", '
            ),
            column_description="Keyed by $${id}.",
            source_description="Raw orders, keyed by $${order_key}.",
            expected_comments={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders": "Orders for orders, priced in EUR, written ${currency}.",
                "orders.id": "Keyed by ${id}.",
            },
            expected_source_description="Raw orders, keyed by ${order_key}.",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_literal_templates_in_descriptions_when_building_then_the_literal_text_is_stored(
    test_case: LiteralTemplateE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = described_templates_project(
        tmp_path,
        (test_case.model_settings, test_case.column_description, test_case.source_description),
    )

    build_succeeds(project_dir)
    dag: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "dag", "--json"), project_dir=project_dir
    )

    assert duckdb_relation_comments(project_dir) == test_case.expected_comments
    assert dag.returncode == 0, dag.stdout + dag.stderr
    descriptions: dict[str, str] = {
        node["name"]: node["description"] for node in json.loads(dag.stdout)["nodes"]
    }
    assert descriptions["raw_orders"] == test_case.expected_source_description


@pytest.mark.parametrize(
    "test_case",
    [
        EnvironmentDescriptionE2ETestCase(
            description="a model description",
            model_settings='description "Orders in ${ENV:SQB_DESCRIPTION_REGION}.", ',
            column_description="Order id.",
            source_description="Raw orders.",
            expected_message=(
                "model 'orders' description reads ${ENV:SQB_DESCRIPTION_REGION}; remove it,"
                " or write $${ENV:SQB_DESCRIPTION_REGION} for the literal text"
            ),
        ),
        EnvironmentDescriptionE2ETestCase(
            description="a column description",
            model_settings='description "Orders.", ',
            column_description="Order id in ${ENV:SQB_DESCRIPTION_REGION}.",
            source_description="Raw orders.",
            expected_message=(
                "model 'orders' column 'id' description reads ${ENV:SQB_DESCRIPTION_REGION};"
                " remove it, or write $${ENV:SQB_DESCRIPTION_REGION} for the literal text"
            ),
        ),
        EnvironmentDescriptionE2ETestCase(
            description="a model description set in a path default",
            model_settings="",
            column_description="Order id.",
            source_description="Raw orders.",
            expected_message=(
                "model 'orders' description reads ${ENV:SQB_DESCRIPTION_REGION}; remove it,"
                " or write $${ENV:SQB_DESCRIPTION_REGION} for the literal text"
            ),
            project_settings=(
                '\n[path_defaults."*"]\ndescription = "Orders in ${ENV:SQB_DESCRIPTION_REGION}."\n'
            ),
        ),
        EnvironmentDescriptionE2ETestCase(
            description="a source description",
            model_settings='description "Orders.", ',
            column_description="Order id.",
            source_description="Raw orders in ${ENV:SQB_DESCRIPTION_REGION}.",
            expected_message=(
                "source 'raw_orders' description reads ${ENV:SQB_DESCRIPTION_REGION}; remove it,"
                " or write $${ENV:SQB_DESCRIPTION_REGION} for the literal text"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_description_reading_an_environment_variable_when_building_then_compile_refuses_it(
    test_case: EnvironmentDescriptionE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = described_templates_project(
        tmp_path,
        (test_case.model_settings, test_case.column_description, test_case.source_description),
        test_case.project_settings,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
        env={"SQB_DESCRIPTION_REGION": "eu-private-region"},
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    assert test_case.expected_message in output
    assert "eu-private-region" not in output


@pytest.mark.parametrize(
    "test_case",
    [
        VariableLiteralTemplateE2ETestCase(
            description="a variable's literal template and an environment value's templates",
            model_settings='description "Sold in ${region}.", ',
            project_settings=(
                'label = "Priced in $${currency}"\nregion = "${ENV:SQB_LITERAL_REGION}"\n'
            ),
            environment_value="eu$${zone}${rack}",
            expected_rows=[("Priced in ${currency}", "eu$${zone}${rack}")],
            expected_model_comment="Sold in eu$${zone}${rack}.",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_literal_templates_in_a_variable_and_the_environment_when_building_then_sql_and_comments_read_them_as_written(
    test_case: VariableLiteralTemplateE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = described_templates_project(
        tmp_path,
        (test_case.model_settings, "Order id.", "Raw orders."),
        test_case.project_settings,
        "id, amount, '@@label' AS label, '@@region' AS region",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
        env={"SQB_LITERAL_REGION": test_case.environment_value},
    )

    assert result.returncode == 0, result.stdout + result.stderr
    connection: duckdb.DuckDBPyConnection = duckdb.connect(
        str(project_dir / "warehouse.duckdb"), read_only=True
    )
    try:
        rows: list[tuple[str, str]] = connection.execute(
            "SELECT DISTINCT label, region FROM orders"
        ).fetchall()
    finally:
        connection.close()
    assert rows == test_case.expected_rows
    assert duckdb_relation_comments(project_dir)["orders"] == test_case.expected_model_comment


@pytest.mark.parametrize(
    "test_case",
    [
        PartialColumnsCommentsE2ETestCase(
            description="COLUMNS(*) and an opened struct carry every column comment",
            expected_comments={
                "orders_columns": "Every column of a named query, selected with COLUMNS(*).",
                "orders_columns.a": "Column a.",
                "orders_columns.b": "Column b.",
                "orders_struct": "A struct opened into its fields with UNNEST.",
                "orders_struct.a": "Field a.",
                "orders_struct.b": "Field b.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_partly_known_columns_when_building_then_first_and_unchanged_builds_comment_them(
    test_case: PartialColumnsCommentsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = tmp_path / "duckdb_partial_column_comments"
    shutil.copytree(_PARTIAL_COLUMNS_FIXTURE, project_dir)

    build_succeeds(project_dir)
    first: dict[str, object] = duckdb_relation_comments(project_dir)
    build_succeeds(project_dir)

    assert first == test_case.expected_comments
    assert duckdb_relation_comments(project_dir) == test_case.expected_comments


@pytest.mark.parametrize(
    "test_case",
    [
        OpenOutputColumnsE2ETestCase(
            description="a struct opened between columns and COLUMNS(*) over a named query",
            expected_comments={
                "orders_shipments": "Orders with their shipment as a struct.",
                "orders_shipments.id": "Order id.",
                "orders_shipments.shipment": "Shipment.",
                "orders_shipments.amount": "Amount.",
                "orders_opened": "The shipment struct opened between two columns with UNNEST.",
                "orders_opened.id": "Order id.",
                "orders_opened.carrier": "Shipment carrier.",
                "orders_opened.weight": "Shipment weight.",
                "orders_opened.amount": "Amount.",
                "orders_named": "Every column of a named query, selected with COLUMNS(*).",
                "orders_named.id": "Order id.",
                "orders_named.amount": "Amount.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_columns_over_outputs_compile_cannot_list_when_building_then_none_is_reported_missing(
    test_case: OpenOutputColumnsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = tmp_path / "duckdb_open_output_declared_columns"
    shutil.copytree(_OPEN_OUTPUT_FIXTURE, project_dir)

    build_succeeds(project_dir)

    assert duckdb_relation_comments(project_dir) == test_case.expected_comments


@pytest.mark.parametrize(
    "test_case",
    [
        OpenOutputMissingColumnE2ETestCase(
            description="a column the listed output leaves out",
            model_sql=(
                'MODEL (description "Orders.", materialized table,'
                ' columns (id (description "Order id."), refunded (description "Refunded.")));\n\n'
                'SELECT id, amount FROM __ref("orders_shipments")\n'
            ),
            expected_message=(
                "declared column 'refunded' was not found in statically inferred output"
                " for model 'orders_listed'"
            ),
            expected_missing_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_listed_output_beside_open_ones_when_compiling_then_only_its_missing_column_fails(
    test_case: OpenOutputMissingColumnE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = tmp_path / "duckdb_open_output_declared_columns"
    shutil.copytree(_OPEN_OUTPUT_FIXTURE, project_dir)
    (project_dir / "sql/models/orders_listed.sql").write_text(test_case.model_sql)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    assert test_case.expected_message in output
    assert output.count("error[K001]") == test_case.expected_missing_count, output
