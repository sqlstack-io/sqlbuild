"""Real-warehouse e2e: declared keys become NOT ENFORCED constraints, survive a rebuild, and change in place."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryDeclaredKeysE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    bigquery_order_ids,
    bigquery_table_keys,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    declared_keys_customer_regions_model,
    declared_keys_customers_model,
    declared_keys_orders_model,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    plan_warning_codes,
    plan_warning_messages,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryDeclaredKeysE2ETestCase(
            description=(
                "keys reach the tables; foreign keys to a non-key column, to a view or to the model "
                "itself stay audit-only; "
                "a rebuilt table gets its key again, and a changed key alters the incremental table"
            ),
            first_keys=(
                "primary [order_id], foreign ["
                '(columns [customer_id], to __ref("customers"), fields [customer_id]), '
                '(columns [region], to __ref("customers"), fields [region]), '
                '(columns [customer_id], to __ref("customer_regions"), fields [customer_id]), '
                '(columns [order_id], to __ref("orders"), fields [order_id])]'
            ),
            changed_keys="primary [order_id, region]",
            expected_warning_codes=("AUDIT_ONLY_FOREIGN_KEYS",),
            expected_audit_only_keys=(
                'foreign keys (region) to __ref("customers") (region), '
                '(customer_id) to __ref("customer_regions") (customer_id), '
                '(order_id) to __ref("orders") (order_id) are checked by their audit only'
            ),
            expected_first_order_keys=(
                ("order_id",),
                ((("customer_id",), "customers", ("customer_id",)),),
            ),
            expected_changed_order_keys=(("order_id", "region"), ()),
            expected_customer_primary_key=("customer_id",),
            expected_order_ids=(1, 2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_keys_when_building_on_bigquery_then_tables_carry_them(
    tmp_path: Path, test_case: BigQueryDeclaredKeysE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_keys")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_keys",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_keys", dataset_name=dataset_name
            ),
            "sql/models/customers.sql": declared_keys_customers_model(),
            "sql/models/customer_regions.sql": declared_keys_customer_regions_model(),
            "sql/models/orders.sql": declared_keys_orders_model(
                keys=test_case.first_keys, order_ids=(1, 2)
            ),
        },
    )
    try:
        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        first_order_keys: object = bigquery_table_keys(dataset_name=dataset_name, table="orders")
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            declared_keys_orders_model(keys=test_case.changed_keys, order_ids=(3,)),
            encoding="utf-8",
        )
        changed: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert (plan.returncode, first.returncode, changed.returncode) == (0, 0, 0), (
            plan.stderr + first.stdout + first.stderr + changed.stdout + changed.stderr
        )
        assert plan_warning_codes(plan.stdout) == test_case.expected_warning_codes
        assert (
            plan_warning_messages(plan.stdout)["AUDIT_ONLY_FOREIGN_KEYS"].split(":", 1)[0]
            == test_case.expected_audit_only_keys
        )
        assert first_order_keys == test_case.expected_first_order_keys
        assert (
            bigquery_table_keys(dataset_name=dataset_name, table="orders")
            == test_case.expected_changed_order_keys
        )
        assert bigquery_table_keys(dataset_name=dataset_name, table="customers") == (
            test_case.expected_customer_primary_key,
            (),
        )
        assert bigquery_order_ids(dataset_name) == test_case.expected_order_ids
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
