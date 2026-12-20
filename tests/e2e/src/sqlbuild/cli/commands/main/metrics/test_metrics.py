"""`sqb metrics` reads the project's semantics as SQLMetric, compiled in memory."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import semantic_layer_project
from tests.e2e.src.sqlbuild.cli.commands.main.metrics._test_types import (
    MetricsFailureTestCase,
    MetricsRelationTestCase,
    MetricsSchemaTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.metrics.helpers import (
    COMPILE_QUERY,
    METRICS_FILE,
    PROJECT_FILE,
    run_metrics,
)


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsSchemaTestCase(
            description="a view lists the metrics its file declares, model metrics by model",
            command=("schema", "finance", "--json"),
            expected_view_metrics=(
                "fct_orders.total_revenue",
                "fct_orders.order_count",
                "fct_orders.avg_order_value",
                "country_revenue_share",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_semantic_layer_when_showing_a_view_then_it_lists_its_metrics_and_writes_nothing(
    test_case: MetricsSchemaTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(tmp_path, PROJECT_FILE, ("", ""))

    shown: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert shown.returncode == 0, shown.stdout + shown.stderr
    details: Any = json.loads(shown.stdout)
    assert [detail["kind"] for detail in details] == ["view"]
    assert tuple(metric["name"] for metric in details[0]["metrics"]) == (
        test_case.expected_view_metrics
    )
    assert not (project_dir / "target/semantic.json").exists()


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsRelationTestCase(
            description="the default target's schema",
            replacement=("", ""),
            expected_relation="main.fct_orders",
            expected_absent_relation="analytics.fct_orders",
        ),
        MetricsRelationTestCase(
            description="a target building into another schema",
            replacement=('schema = "main"', 'schema = "analytics"'),
            expected_relation="analytics.fct_orders",
            expected_absent_relation="main.fct_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_target_schema_when_compiling_a_query_then_the_sql_reads_the_built_relation(
    test_case: MetricsRelationTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(tmp_path, PROJECT_FILE, test_case.replacement)

    compiled: subprocess.CompletedProcess[str] = run_metrics(project_dir, COMPILE_QUERY)

    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    assert re.search(rf"\b{re.escape(test_case.expected_relation)}\b", compiled.stdout)
    assert not re.search(rf"\b{re.escape(test_case.expected_absent_relation)}\b", compiled.stdout)


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsFailureTestCase(
            description="a metric reading an undeclared metric fails validation",
            model_file=METRICS_FILE,
            replacement=("total_revenue / user_count", "total_revenue / no_such_metric"),
            command=("compile",),
            expected_returncode=1,
            expected_stderr_fragment="no_such_metric",
        ),
        MetricsFailureTestCase(
            description="an unknown name names nothing",
            model_file=PROJECT_FILE,
            replacement=("", ""),
            command=("schema", "no_such_view"),
            expected_returncode=3,
            expected_stderr_fragment='"no_such_view" names no view, metric or semantic model',
        ),
        MetricsFailureTestCase(
            description="a query naming an unknown metric cannot be planned",
            model_file=PROJECT_FILE,
            replacement=("", ""),
            command=("compile", "--metrics", "no_such_metric"),
            expected_returncode=4,
            expected_stderr_fragment="no_such_metric",
        ),
        MetricsFailureTestCase(
            description="--sql says the whole query, so --metrics beside it is refused",
            model_file=PROJECT_FILE,
            replacement=("", ""),
            command=("compile", "--sql", "SELECT total_revenue FROM finance", "--metrics", "x"),
            expected_returncode=64,
            expected_stderr_fragment="--sql takes no --view, --metrics",
        ),
        MetricsFailureTestCase(
            description="an unknown --dialect is a usage error, not a load failure",
            model_file=PROJECT_FILE,
            replacement=("", ""),
            command=("compile", "--metrics", "total_revenue", "--dialect", "snowflake"),
            expected_returncode=64,
            expected_stderr_fragment="--dialect",
        ),
        MetricsFailureTestCase(
            description="--export needs --view",
            model_file=PROJECT_FILE,
            replacement=("", ""),
            command=("compile", "--export"),
            expected_returncode=64,
            expected_stderr_fragment="--export needs --view",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_bad_request_when_running_metrics_then_it_exits_with_sqlmetrics_code(
    test_case: MetricsFailureTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(
        tmp_path, test_case.model_file, test_case.replacement
    )

    failed: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert failed.returncode == test_case.expected_returncode, failed.stdout + failed.stderr
    assert test_case.expected_stderr_fragment in failed.stderr
