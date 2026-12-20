"""CLI e2e coverage: semantic blocks and semantic files are read at compile; mistakes stop it."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    SemanticJsonTestCase,
    SemanticLayerPlanTestCase,
    SemanticLayerTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import semantic_layer_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_ORDERS: str = "sql/models/fct_orders.sql"
_TRADES: str = "sql/models/fct_trades.sql"
_USERS: str = "sql/models/dim_users.sql"
_PLANS: str = "sql/models/dim_customer_plans.sql"
_PLAN_COLUMNS: dict[str, str] = {
    "customer_id": "INTEGER",
    "plan_tier": "VARCHAR",
    "updated_at": "TIMESTAMP",
    "valid_from": "TIMESTAMP",
    "valid_to": "TIMESTAMP",
}
_METRICS: str = "semantic/metrics.toml"
_VIEW: str = "semantic/views/finance.toml"
_PROJECT: str = "sqlbuild_project.toml"
_ORDER_SHAPE: str = "sql/schemas/order_shape.sql"
_ORDER_SHAPE_TEXT: str = (
    "SCHEMA (\n  name order_shape,\n  columns (\n    customer_id (type INTEGER),\n  ),\n);\n"
)
_FINANCE_BODY: str = (
    'metrics = ["total_revenue", "order_count", "avg_order_value", "country_revenue_share"]\n'
    'dimensions = ["fct_orders__status", "dim_users__country", "metric_time"]\n'
    "default_filters = [\"fct_orders__status <> 'refunded'\"]\n"
    'rls = ["dim_users__country = @@CTX:country"]\n'
)
_TRADE_ROLES: str = (
    "    entities (\n      buyer (column buyer_id),\n      seller (column seller_id),\n    ),\n"
)
_DOCUMENT_PATHS: list[str] = [
    "sql/models/dim_customer_plans.sql",
    "sql/models/dim_users.sql",
    "sql/models/fct_orders.sql",
    "sql/models/fct_trades.sql",
    "semantic/metrics.toml",
    "semantic/views/finance.toml",
]
_USER_MODEL: dict[str, object] = {
    "columns": {"user_id": "INTEGER", "country": "VARCHAR", "signed_up_at": "TIMESTAMP"},
    "dimensions": {"country": {}, "signed_up_at": {"type": "time", "granularity": "day"}},
}
_SPINE: dict[str, str] = {"relation": "main.dim_dates", "column": "date_day", "granularity": "day"}
_TRADE_ENTITIES: dict[str, dict[str, str]] = {
    "fct_trades": {"type": "primary", "expr": "trade_id"},
    "buyer": {"type": "foreign", "expr": "buyer_id", "references": "dim_users"},
    "seller": {"type": "foreign", "expr": "seller_id", "references": "dim_users"},
}


_COMPANIES_MODEL: str = """MODEL (
  description 'One row per buying company.',
  materialized table,
  columns (
    company_id (type INTEGER, key primary),
    country (type VARCHAR),
  ),
  semantic (
    dimensions [country],
  ),
);

SELECT 1 AS company_id, 'NL' AS country
"""
_SHIPMENTS_MODEL: str = """MODEL (
  description 'One row per shipment to a buying company.',
  materialized table,
  columns (
    shipment_id (type INTEGER, key primary),
    company_id (type INTEGER, references (to __ref("dim_companies"), field "company_id")),
    shipped_at (type TIMESTAMP),
    weight (type DECIMAL(18, 2)),
  ),
  semantic (
    entities (
      buyer (column company_id),
    ),
    default_time_dimension shipped_at (granularity day),
    metrics (
      total_weight (agg sum, expr weight),
    ),
  ),
);

SELECT 1 AS shipment_id, 1 AS company_id, TIMESTAMP '2026-01-01' AS shipped_at, 1.0 AS weight
"""


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticLayerTestCase(
            description="the fixture's dimensions, metrics, snapshot and named roles compile",
            model_file=_ORDERS,
            replacement=("", ""),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="two foreign keys to one model without entity names",
            model_file=_TRADES,
            replacement=(_TRADE_ROLES, ""),
            expected_exit_code=1,
            expected_error=(
                "error[P001]: sql/models/fct_trades.sql model semantic has 2 foreign keys to "
                "__ref(\"dim_users\") ('buyer_id', 'seller_id'), so each needs an entity name"
            ),
        ),
        SemanticLayerTestCase(
            description="an aggregation the block does not know",
            model_file=_ORDERS,
            replacement=("total_revenue (agg sum,", "total_revenue (agg median,"),
            expected_exit_code=1,
            expected_error=(
                "error[P001]: sql/models/fct_orders.sql model semantic metric 'total_revenue' "
                "has agg 'median'"
            ),
        ),
        SemanticLayerTestCase(
            description="a semantic model defined in a semantic file instead of its header",
            model_file=_METRICS,
            replacement=(
                "[metric.revenue_per_user]",
                '[semantic_model.fct_orders]\nrelation = "fct_orders"\n\n[metric.revenue_per_user]',
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/metrics.toml:1:2: [semantic_model.*] cannot be declared "
                "in a semantic file"
            ),
        ),
        SemanticLayerTestCase(
            description="a template in a view's row-level rule",
            model_file=_VIEW,
            replacement=("@@CTX:country", "'{{ var('country') }}'"),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:6:8: semantic files cannot use {{ }} "
                "or {% %} templates"
            ),
        ),
        SemanticLayerTestCase(
            description="a time spine granularity semantic layers do not know",
            model_file=_PROJECT,
            replacement=('granularity = "day" }', 'granularity = "fortnight" }'),
            expected_exit_code=1,
            expected_error=(
                "semantic.time_spine.granularity must be one of: second, minute, hour, day, "
                "week, month, quarter, year"
            ),
        ),
        SemanticLayerTestCase(
            description="casts to multi-word types and an extracted field in a derived metric compile",
            model_file=_ORDERS,
            replacement=(
                'expr "total_revenue / order_count"',
                'expr "cast(total_revenue as double precision) / nullif(order_count, 0) '
                '* extract(epoch from current_timestamp::timestamp with time zone)"',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="counting a number compiles",
            model_file=_USERS,
            replacement=(
                "user_count (agg count, expr user_id)",
                'user_count (agg count, expr "1")',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a view grouping by an entity compiles",
            model_file=_VIEW,
            replacement=(
                '"dim_users__country", "metric_time"',
                '"dim_users", "metric_time__month"',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a seed as the time spine compiles",
            model_file=_PROJECT,
            replacement=(
                'model = "dim_dates", column = "date_day"',
                'model = "raw_users", column = "user_id"',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a derived metric naming a metric no model declares",
            model_file=_ORDERS,
            replacement=(
                'expr "total_revenue / order_count"',
                'expr "total_revenue / order_total"',
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: sql/models/fct_orders.sql:20:7: semantic metric 'avg_order_value' "
                "names metric 'order_total', which neither model 'fct_orders' nor a semantic "
                "file declares"
            ),
        ),
        SemanticLayerTestCase(
            description="a metric reading a column the header does not declare",
            model_file=_ORDERS,
            replacement=("expr net_amount,", "expr gross_amount,"),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: sql/models/fct_orders.sql:18:36: semantic metric 'total_revenue' "
                "names column 'gross_amount', which model 'fct_orders' does not declare"
            ),
        ),
        SemanticLayerTestCase(
            description="a semantic file metric naming a metric nothing declares",
            model_file=_METRICS,
            replacement=("total_revenue / user_count", "total_revenue / user_total"),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/metrics.toml:1:9: metric 'revenue_per_user' names "
                "metric 'user_total', which no model or semantic file declares"
            ),
        ),
        SemanticLayerTestCase(
            description="a grain excluding a dimension the joined model does not declare",
            model_file=_METRICS,
            replacement=('exclude = ["dim_users__country"]', 'exclude = ["dim_users__region"]'),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/metrics.toml:6:9: metric 'revenue_all_countries' names "
                "'dim_users__region', but the model entity 'dim_users' reaches declares no "
                "dimension 'region'"
            ),
        ),
        SemanticLayerTestCase(
            description="a view listing a dimension the joined model does not declare",
            model_file=_VIEW,
            replacement=(
                '"dim_users__country", "metric_time"',
                '"dim_users__region", "metric_time"',
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:1:16: semantic_view 'finance' names "
                "'dim_users__region', but the model entity 'dim_users' reaches declares no "
                "dimension 'region'"
            ),
        ),
        SemanticLayerTestCase(
            description="a time spine naming a model the project does not declare",
            model_file=_PROJECT,
            replacement=('model = "dim_dates"', 'model = "dim_calendar"'),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: sqlbuild_project.toml:14:1: semantic.time_spine names model "
                "'dim_calendar', which the project does not declare"
            ),
        ),
        SemanticLayerTestCase(
            description="a view whose metric's model has no foreign key its dimensions need",
            model_file=_VIEW,
            replacement=('"country_revenue_share"]', '"country_revenue_share", "total_volume"]'),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:1:16: semantic_view 'finance' names "
                "'fct_orders__status', which metrics of model 'fct_trades' can't read: "
                "'fct_trades' has no foreign key 'fct_orders'"
            ),
        ),
        SemanticLayerTestCase(
            description="a dimension path joining on its model's own entity",
            model_file=_VIEW,
            replacement=(
                '"dim_users__country", "metric_time"',
                '"fct_orders__dim_users__country", "metric_time"',
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:1:16: semantic_view 'finance' names "
                "'fct_orders__dim_users__country', which metrics of model 'fct_orders' can't "
                "read: 'fct_orders' has no foreign key 'fct_orders'"
            ),
        ),
        SemanticLayerTestCase(
            description="a view of named roles, filtered on both and on a date, compiles",
            model_file=_VIEW,
            replacement=(
                _FINANCE_BODY,
                'metrics = ["total_volume"]\n'
                'dimensions = ["buyer__country", "seller__country", "metric_time__month"]\n'
                'default_filters = ["buyer__country <> seller__country", '
                "\"metric_time >= date '2026-01-01'\"]\n"
                'rls = ["buyer__country = @@CTX:country"]\n',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a view default filter naming a dimension no model declares",
            model_file=_VIEW,
            replacement=("fct_orders__status <> 'refunded'", "fct_orders__state <> 'refunded'"),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:1:16: semantic_view 'finance' "
                "default_filters \"fct_orders__state <> 'refunded'\" names 'fct_orders__state', "
                "but the model entity 'fct_orders' reaches declares no dimension 'state'"
            ),
        ),
        SemanticLayerTestCase(
            description="a header metric filter naming a column the header does not declare",
            model_file=_ORDERS,
            replacement=(
                "expr net_amount, filter \"status = 'paid'\"",
                "expr net_amount, filter \"state = 'paid'\"",
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: sql/models/fct_orders.sql:18:7: semantic metric 'total_revenue' "
                "filters on 'state', which model 'fct_orders' does not declare as a column or "
                "dimension"
            ),
        ),
        SemanticLayerTestCase(
            description="a header metric filter on a dimension expression and a date compiles",
            model_file=_ORDERS,
            replacement=(
                "expr net_amount, filter \"status = 'paid'\"",
                "expr net_amount, filter \"order_month >= date '2026-01-01' and status in ('paid')\"",
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="view filters using SQL beyond dimension paths compile",
            model_file=_VIEW,
            replacement=(
                "default_filters = [\"fct_orders__status <> 'refunded'\"]\n",
                "default_filters = [\"fct_orders__status = any(array['paid'])\", "
                '"metric_time >= current_date - interval 3 days", '
                '"dim_users__country <> current_user"]\n',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a header metric filter on a list literal compiles",
            model_file=_ORDERS,
            replacement=(
                "expr net_amount, filter \"status = 'paid'\"",
                "expr net_amount, filter \"status = any(array['paid'])\"",
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a snapshot metric filtered on its validity column compiles",
            model_file=_PLANS,
            replacement=(
                "    dimensions [plan_tier],\n",
                "    dimensions [plan_tier],\n    metrics (\n"
                '      active_customers (agg count_distinct, expr customer_id, filter "valid_to is null"),\n'
                "    ),\n",
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a view of a header metric that reads itself twice finishes the compile",
            model_file=_ORDERS,
            replacement=(
                'avg_order_value (expr "total_revenue / order_count")',
                'avg_order_value (expr "avg_order_value + avg_order_value")',
            ),
            expected_exit_code=0,
            expected_error="",
        ),
        SemanticLayerTestCase(
            description="a sum over a text column",
            model_file=_ORDERS,
            replacement=("agg sum, expr net_amount,", "agg sum, expr status,"),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: sql/models/fct_orders.sql:18:7: semantic metric 'total_revenue' "
                "takes sum of column 'status', whose type VARCHAR holds no numbers"
            ),
        ),
        SemanticLayerTestCase(
            description="a separate measures block",
            model_file=_ORDERS,
            replacement=("    metrics (\n", "    measures (\n"),
            expected_exit_code=1,
            expected_error=(
                "error[P001]: sql/models/fct_orders.sql model semantic block has unsupported "
                "key 'measures'"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_semantic_blocks_when_compiling_then_mistakes_stop_the_compile(
    test_case: SemanticLayerTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(
        tmp_path, test_case.model_file, test_case.replacement
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode == test_case.expected_exit_code, output
    assert test_case.expected_error in output


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticLayerTestCase(
            description="one role name keyed to two models that both declare the dimension",
            model_file=_VIEW,
            replacement=(
                _FINANCE_BODY,
                'metrics = ["total_volume"]\ndimensions = ["buyer__country"]\n',
            ),
            expected_exit_code=1,
            expected_error=(
                "error[D013]: semantic/views/finance.toml:1:16: semantic_view 'finance' names "
                "'buyer__country', but models 'dim_companies' and 'dim_users' are each keyed by "
                "entity 'buyer' and declare it"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_one_role_name_for_two_targets_when_a_view_reads_it_then_the_compile_refuses_it(
    test_case: SemanticLayerTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(
        tmp_path, test_case.model_file, test_case.replacement
    )
    (project_dir / "sql/models/dim_companies.sql").write_text(_COMPANIES_MODEL, encoding="utf-8")
    (project_dir / "sql/models/fct_shipments.sql").write_text(_SHIPMENTS_MODEL, encoding="utf-8")

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode == test_case.expected_exit_code, output
    assert test_case.expected_error in output


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticLayerTestCase(
            description="keys on a bound schema's columns skip the checks with a note",
            model_file=_ORDERS,
            replacement=(
                "  columns (\n    order_id (type INTEGER, key primary),\n"
                '    customer_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),\n',
                "  model_schema order_shape,\n"
                '  keys (foreign [(columns [customer_id], to __ref("dim_users"), fields [user_id])]),\n'
                "  columns (\n    order_id (type INTEGER, key primary),\n",
            ),
            expected_exit_code=0,
            expected_error=(
                "note: semantic references aren't checked: model 'fct_orders' binds a "
                "model_schema whose columns its keys name, which compile checks later"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_schema_bound_model_when_compiling_then_the_skipped_checks_are_noted(
    test_case: SemanticLayerTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(
        tmp_path, test_case.model_file, test_case.replacement
    )
    schema: Path = project_dir / _ORDER_SHAPE
    schema.parent.mkdir(parents=True, exist_ok=True)
    schema.write_text(_ORDER_SHAPE_TEXT, encoding="utf-8")

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode == test_case.expected_exit_code, output
    assert test_case.expected_error in output


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticLayerPlanTestCase(
            description="dropping a metric's filter changes no model",
            model_file=_ORDERS,
            replacement=(
                "order_count (agg count_distinct, expr order_id, filter \"status = 'paid'\")",
                "order_count (agg count_distinct, expr order_id)",
            ),
            expected_reasons={"fct_orders": "no_change"},
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_built_model_when_only_its_semantic_block_changes_then_the_plan_keeps_it(
    test_case: SemanticLayerPlanTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(tmp_path, _ORDERS, ("", ""))
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert built.returncode == 0, built.stdout + built.stderr
    model: Path = project_dir / test_case.model_file
    old, new = test_case.replacement
    model.write_text(model.read_text(encoding="utf-8").replace(old, new), encoding="utf-8")

    planned: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json"), project_dir=project_dir
    )

    assert planned.returncode == 0, planned.stdout + planned.stderr
    reasons: dict[str, str] = {
        str(model["name"]): str(model["reason"]) for model in json.loads(planned.stdout)["models"]
    }
    assert {
        name: reasons[name] for name in test_case.expected_reasons
    } == test_case.expected_reasons


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticJsonTestCase(
            description="every model header and semantic file, with the spine's relation",
            model_file=_ORDERS,
            replacement=("", ""),
            expected_paths=_DOCUMENT_PATHS,
            expected_time_spine=_SPINE,
            expected_trade_entities=_TRADE_ENTITIES,
            expected_user_model=_USER_MODEL,
        ),
        SemanticJsonTestCase(
            description="a listed default time dimension is a time dimension; untyped columns omit columns",
            model_file=_USERS,
            replacement=(
                "    country (type VARCHAR),\n    signed_up_at (type TIMESTAMP),\n  ),\n"
                "  semantic (\n    default_time_dimension signed_up_at (granularity day),\n"
                "    dimensions [country],",
                '    country (description "Where the user lives."),\n'
                "    signed_up_at (type TIMESTAMP),\n  ),\n"
                "  semantic (\n    default_time_dimension signed_up_at (granularity day),\n"
                "    dimensions [country, signed_up_at],",
            ),
            expected_paths=_DOCUMENT_PATHS,
            expected_time_spine=_SPINE,
            expected_trade_entities=_TRADE_ENTITIES,
            expected_user_model={
                "columns": None,
                "dimensions": _USER_MODEL["dimensions"],
            },
        ),
        SemanticJsonTestCase(
            description="a key to a model without semantics is left out, so it joins nothing",
            model_file=_TRADES,
            replacement=(
                'seller_id (type INTEGER, references (to __ref("dim_users"), field "user_id"))',
                'seller_id (type INTEGER, references (to __seed("raw_users"), field "user_id"))',
            ),
            expected_paths=_DOCUMENT_PATHS,
            expected_time_spine=_SPINE,
            expected_trade_entities={
                name: entry for name, entry in _TRADE_ENTITIES.items() if name != "seller"
            },
            expected_user_model=_USER_MODEL,
        ),
        SemanticJsonTestCase(
            description="a seed time spine has its built relation",
            model_file=_PROJECT,
            replacement=(
                'model = "dim_dates", column = "date_day"',
                'model = "raw_users", column = "signed_up_at"',
            ),
            expected_paths=_DOCUMENT_PATHS,
            expected_time_spine={
                "relation": "main.raw_users",
                "column": "signed_up_at",
                "granularity": "day",
            },
            expected_trade_entities=_TRADE_ENTITIES,
            expected_user_model=_USER_MODEL,
        ),
        SemanticJsonTestCase(
            description="a project without a time spine writes none",
            model_file=_PROJECT,
            replacement=(
                '[semantic]\ntime_spine = { model = "dim_dates", column = "date_day", '
                'granularity = "day" }\n',
                "",
            ),
            expected_paths=_DOCUMENT_PATHS,
            expected_time_spine=None,
            expected_trade_entities=_TRADE_ENTITIES,
            expected_user_model=_USER_MODEL,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_semantic_layer_when_compiling_the_manifest_then_semantic_json_describes_it(
    test_case: SemanticJsonTestCase, tmp_path: Path
) -> None:
    project_dir: Path = semantic_layer_project(
        tmp_path, test_case.model_file, test_case.replacement
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--manifest"), project_dir=project_dir
    )

    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    document: Any = json.loads((project_dir / "target/semantic.json").read_text(encoding="utf-8"))
    by_path: dict[str, Any] = {entry["path"]: entry for entry in document["documents"]}
    trades: Any = by_path[_TRADES]["semantic_model"]["fct_trades"]
    assert document["semantic_version"] == 1
    assert [entry["path"] for entry in document["documents"]] == test_case.expected_paths
    assert document.get("time_spine") == test_case.expected_time_spine
    assert trades["entities"] == test_case.expected_trade_entities
    assert trades["relation"] == "main.fct_trades"
    users: Any = by_path[_USERS]["semantic_model"]["dim_users"]
    assert {key: users.get(key) for key in test_case.expected_user_model} == (
        test_case.expected_user_model
    )
    assert by_path[_PLANS]["semantic_model"]["dim_customer_plans"]["columns"] == _PLAN_COLUMNS
