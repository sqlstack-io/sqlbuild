"""Warehouse-only aggregates and `ORDER BY ALL` compile as their warehouses read them, with nothing connected: Databricks' `collect_list` and BigQuery's `logical_or`, `logical_and` and `countif` group like any aggregate, and `ORDER BY ALL` orders by every selected column unless a column named `all` exists, which then wins."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    WarehouseEdgeCaseCompileTestCase,
    WarehouseEdgeCaseLineageTestCase,
    WarehouseEdgeCaseUsesTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import edge_case_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_DATABRICKS: str = "databricks_order_by_all_and_collect_list"
_BIGQUERY: str = "bigquery_logical_aggregates"
_CONTROL: str = 'MODEL (description "A control the compile refuses.");\n\n{sql}\n'


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseEdgeCaseCompileTestCase(
            description="on Databricks collect_list and ORDER BY ALL with and without a column named all compile",
            fixture=_DATABRICKS,
            models={},
            expected_error_codes=[],
            expected_exit_code=0,
        ),
        WarehouseEdgeCaseCompileTestCase(
            description="on BigQuery logical_or, logical_and and countif compile",
            fixture=_BIGQUERY,
            models={},
            expected_error_codes=[],
            expected_exit_code=0,
        ),
        WarehouseEdgeCaseCompileTestCase(
            description="on Databricks a column neither grouped nor aggregated is refused",
            fixture=_DATABRICKS,
            models={
                "control.sql": _CONTROL.format(
                    sql='SELECT entity_id, event_id FROM __ref("events") GROUP BY entity_id'
                )
            },
            expected_error_codes=["B230"],
            expected_exit_code=1,
        ),
        WarehouseEdgeCaseCompileTestCase(
            description="on BigQuery a column neither grouped nor aggregated is refused",
            fixture=_BIGQUERY,
            models={
                "control.sql": _CONTROL.format(
                    sql='SELECT entity_id, is_active FROM __ref("events") GROUP BY entity_id'
                )
            },
            expected_error_codes=["B230"],
            expected_exit_code=1,
        ),
        WarehouseEdgeCaseCompileTestCase(
            description="on Databricks ORDER BY ALL over a table with a column named all joined to itself is ambiguous",
            fixture=_DATABRICKS,
            models={
                "control.sql": _CONTROL.format(
                    sql='SELECT a.entity_id FROM __ref("events_with_all") a '
                    'JOIN __ref("events_with_all") b ON a.entity_id = b.entity_id ORDER BY ALL'
                )
            },
            expected_error_codes=["B003"],
            expected_exit_code=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_edge_case_project_when_compiled_then_only_its_controls_are_refused(
    test_case: WarehouseEdgeCaseCompileTestCase, tmp_path: Path
) -> None:
    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"),
        project_dir=edge_case_project(tmp_path, test_case.fixture, test_case.models),
    )

    output: str = compiled.stdout + compiled.stderr
    assert (
        re.findall(r"^error\[([A-Z0-9]+)\]", output, flags=re.MULTILINE),
        compiled.returncode,
    ) == (test_case.expected_error_codes, test_case.expected_exit_code), output


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseEdgeCaseLineageTestCase(
            description="on Databricks collect_list aggregates the event IDs it collects",
            fixture=_DATABRICKS,
            column="event_ids_by_entity.event_ids",
            expected_trace=("events", "event_id", "aggregation"),
        ),
        WarehouseEdgeCaseLineageTestCase(
            description="on BigQuery logical_or aggregates the flag it reads",
            fixture=_BIGQUERY,
            column="entities_ever_active.ever_active",
            expected_trace=("events", "is_active", "aggregation"),
        ),
        WarehouseEdgeCaseLineageTestCase(
            description="on BigQuery logical_and aggregates the flag it reads",
            fixture=_BIGQUERY,
            column="entities_always_active.always_active",
            expected_trace=("events", "is_active", "aggregation"),
        ),
        WarehouseEdgeCaseLineageTestCase(
            description="on BigQuery countif aggregates the flag it counts",
            fixture=_BIGQUERY,
            column="entities_active_events.active_events",
            expected_trace=("events", "is_active", "aggregation"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_edge_case_column_when_traced_then_it_reaches_its_input_column(
    test_case: WarehouseEdgeCaseLineageTestCase, tmp_path: Path
) -> None:
    traced: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "lineage", test_case.column, "--direction", "upstream", "--json"),
        project_dir=edge_case_project(tmp_path, test_case.fixture, {}),
    )

    assert traced.returncode == 0, traced.stdout + traced.stderr
    trace: list[dict[str, object]] = json.loads(traced.stdout)["trace"]
    edges: list[tuple[object, object, object]] = [
        (edge["source"]["resource_name"], edge["source"]["column_name"], edge["transform"])  # type: ignore[index]
        for edge in trace
    ]
    assert edges == [test_case.expected_trace], traced.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        WarehouseEdgeCaseUsesTestCase(
            description="on Databricks ORDER BY ALL orders by a column named all instead of the keyword",
            fixture=_DATABRICKS,
            model="events_ordered_by_all_column",
            expected_uses=[("events_with_all", "all", "order_by", "ALL")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_edge_case_model_when_its_uses_are_listed_then_each_names_the_column_it_reads(
    test_case: WarehouseEdgeCaseUsesTestCase, tmp_path: Path
) -> None:
    traced: subprocess.CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "lineage",
            test_case.model,
            "--include-uses",
            "--direction",
            "upstream",
            "--json",
        ),
        project_dir=edge_case_project(tmp_path, test_case.fixture, {}),
    )

    assert traced.returncode == 0, traced.stdout + traced.stderr
    uses: list[dict[str, object]] = json.loads(traced.stdout)["semantic_uses"]
    assert [
        (use["source"]["resource_name"], use["source"]["column"], use["context"], use["expression"])  # type: ignore[index]
        for use in uses
    ] == test_case.expected_uses, traced.stdout
