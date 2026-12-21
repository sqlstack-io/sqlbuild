"""A semantic view's `export` becomes a model SQLMetric generates, built by `sqb build` like any other."""

from __future__ import annotations

import datetime
import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.metrics._test_types import (
    MetricsExportChangeTestCase,
    MetricsExportRefusalTestCase,
    MetricsExportSelectionTestCase,
    MetricsExportTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.metrics.helpers import (
    EXPORT_VIEWS,
    EXPORTS_FILE,
    built,
    exported,
    exporting_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

# From the seeds: user 1 (GB) paid 42.50 in January and 7.25 in February; user 2's (DE) order was
# refunded, so paid revenue leaves DE out.
_GB_PAID: tuple[object, ...] = ("GB", Decimal("49.75"), 2)


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsExportTestCase(
            description="a table export holds paid revenue and orders by country",
            view="country_revenue",
            expected_relation_type="BASE TABLE",
            expected_rows=[_GB_PAID],
        ),
        MetricsExportTestCase(
            description="a view export holds paid revenue by month",
            view="monthly_revenue",
            expected_relation_type="VIEW",
            expected_rows=[
                (datetime.datetime(2026, 1, 1), Decimal("42.50")),
                (datetime.datetime(2026, 2, 1), Decimal("7.25")),
            ],
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_view_with_an_export_when_building_then_its_relation_holds_the_views_rows(
    test_case: MetricsExportTestCase, tmp_path: Path
) -> None:
    project_dir: Path = exporting_project(tmp_path)

    stdout: str = built(project_dir)

    assert f"{test_case.view}  (from metric view)" in stdout
    relation_type, rows = exported(project_dir, test_case.view)
    assert relation_type == test_case.expected_relation_type
    assert rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsExportChangeTestCase(
            description="a metric added to the view",
            changed_file=EXPORTS_FILE,
            replacement=(
                'metrics = ["total_revenue", "order_count"]',
                'metrics = ["total_revenue", "order_count", "avg_order_value"]',
            ),
            expected_rows=[(*_GB_PAID, 24.875)],
        ),
        MetricsExportChangeTestCase(
            description="a metric's filter changed in its model's header only",
            changed_file="sql/models/fct_orders.sql",
            replacement=(
                "total_revenue (agg sum, expr net_amount, filter \"status = 'paid'\")",
                "total_revenue (agg sum, expr net_amount)",
            ),
            expected_rows=[("DE", Decimal("19.99"), None), _GB_PAID],
        ),
        MetricsExportChangeTestCase(
            description="a new paid order in the seed the view's model reads",
            changed_file="sql/seeds/raw_orders.csv",
            replacement=(
                "12,1,2026-02-12 12:00:00,paid,7.25\n",
                "12,1,2026-02-12 12:00:00,paid,7.25\n13,2,2026-02-20 09:00:00,paid,30.00\n",
            ),
            expected_rows=[("DE", Decimal("30.00"), 1), _GB_PAID],
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_built_export_when_its_definition_or_data_changes_then_the_next_build_rewrites_it(
    test_case: MetricsExportChangeTestCase, tmp_path: Path
) -> None:
    project_dir: Path = exporting_project(tmp_path)
    built(project_dir)
    changed: Path = project_dir / test_case.changed_file
    old, new = test_case.replacement
    text: str = changed.read_text(encoding="utf-8")
    assert old in text
    changed.write_text(text.replace(old, new), encoding="utf-8")

    built(project_dir)

    assert exported(project_dir, "country_revenue")[1] == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsExportSelectionTestCase(
            description="the exports' tag selects both exports and none of the models they read",
            selector="tag:sqlmetric_export",
            expected_rows=(
                "country_revenue  (from metric view)",
                "monthly_revenue  (from metric view)",
            ),
            expected_absent="fct_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_built_exports_when_selecting_their_tag_then_only_the_exports_build(
    test_case: MetricsExportSelectionTestCase, tmp_path: Path
) -> None:
    project_dir: Path = exporting_project(tmp_path)
    built(project_dir)

    stdout: str = built(project_dir, ("build", "--select", test_case.selector))

    for row in test_case.expected_rows:
        assert row in stdout
    assert test_case.expected_absent not in stdout


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsExportRefusalTestCase(
            description="an export named like a model",
            views=EXPORT_VIEWS.replace(
                "[semantic_view.country_revenue]", "[semantic_view.dim_users]"
            ),
            expected_stderr_fragments=(
                "semantic view 'dim_users' exports model 'dim_users'",
                "sql/models/dim_users.sql already defines",
            ),
        ),
        MetricsExportRefusalTestCase(
            description="an export schema that can't be written in a model header",
            views=EXPORT_VIEWS.replace('schema = "bi" }', 'schema = "bi-exports" }', 1),
            expected_stderr_fragments=("its export schema 'bi-exports' must be letters",),
        ),
        MetricsExportRefusalTestCase(
            description="an export of a view that filters rows per caller",
            views=EXPORT_VIEWS + 'rls = ["dim_users__country = @@CTX:country"]\n',
            expected_stderr_fragments=("filters rows per caller with rls or @@CTX",),
        ),
        MetricsExportRefusalTestCase(
            description="a mistake in a model's semantic block, named in the refusal",
            views=EXPORT_VIEWS,
            expected_stderr_fragments=(
                "can't be read before compile (model 'fct_orders': ",
                "metric 'total_revenue' has agg 'median'",
            ),
            header=("total_revenue (agg sum,", "total_revenue (agg median,"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_an_export_sqlbuild_cannot_build_when_compiling_then_it_stops(
    test_case: MetricsExportRefusalTestCase, tmp_path: Path
) -> None:
    project_dir: Path = exporting_project(tmp_path, test_case.views)
    orders: Path = project_dir / "sql/models/fct_orders.sql"
    orders.write_text(
        orders.read_text(encoding="utf-8").replace(*test_case.header), encoding="utf-8"
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    assert result.returncode != 0, result.stdout
    for fragment in test_case.expected_stderr_fragments:
        assert fragment in result.stderr, result.stderr
