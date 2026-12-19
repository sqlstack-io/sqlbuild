"""Helpers for BigQuery CLI e2e tests."""

from __future__ import annotations

from pathlib import Path
from shutil import copytree
from typing import Any

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    WAFFLE_SHOP_DIR,
    prepare_source_loader_strategies,
    stringify_warehouse_rows,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    bigquery_table_keys as read_bigquery_table_keys,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    build_bigquery_connection_config,
    build_unique_dataset_name,
    fetch_rows,
    qualified_name,
)


def build_bigquery_local_config(*, environment: str = "dev", location: str) -> str:
    """Build a local config pointing the project at BigQuery."""

    return (
        'adapter = "bigquery"\n'
        f'target = "{environment}"\n\n'
        "[connection]\n"
        'project = "${ENV:SQB_TEST_BIGQUERY_PROJECT}"\n'
        f'location = "{location}"\n'
    )


def build_bigquery_project_toml(*, project_name: str, dataset_name: str) -> str:
    """Build project TOML for an inline BigQuery e2e project."""

    project_id: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
    location: str = str(build_bigquery_connection_config(schema=dataset_name)["location"])
    return (
        f'name = "{project_name}"\n'
        'adapter = "bigquery"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        'project = "${ENV:SQB_TEST_BIGQUERY_PROJECT}"\n'
        f'location = "{location}"\n\n'
        "[targets.dev]\n"
        f'database = "{project_id}"\n'
        f'schema = "{dataset_name}"\n'
        'defer_sources_to = "dev"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
    )


def build_bigquery_cursor_project_files(*, project_toml: str, dataset_name: str) -> dict[str, str]:
    """Cursor merges keyed on `event_id`, reading `raw_events` directly and through a view."""

    cursor_header: str = (
        "MODEL (\n"
        '  description "Events merged by update time.",\n'
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [event_id],\n"
        "  cursor updated_at,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain second,\n"
        ");\n\n"
    )
    return {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_events\n"
            "    description: Synthetic events.\n"
            f"    schema: {dataset_name}\n"
            "    table: raw_events\n"
        ),
        "sql/models/staged_events.sql": (
            'MODEL (\n  description "Events as loaded.",\n  materialized view,\n);\n\n'
            'SELECT event_id, updated_at FROM __source("raw_events")\n'
        ),
        "sql/models/events_from_source.sql": (
            cursor_header + 'SELECT event_id, updated_at FROM __source("raw_events")\n'
        ),
        "sql/models/events_from_view.sql": (
            cursor_header + 'SELECT event_id, updated_at FROM __ref("staged_events")\n'
        ),
    }


def build_bigquery_source_deferral_project_toml(
    *, project_name: str, dev_dataset_name: str, prod_dataset_name: str
) -> str:
    project_id: str = str(build_bigquery_connection_config(schema=dev_dataset_name)["project"])
    location: str = str(build_bigquery_connection_config(schema=dev_dataset_name)["location"])
    return (
        f'name = "{project_name}"\n'
        'adapter = "bigquery"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        'project = "${ENV:SQB_TEST_BIGQUERY_PROJECT}"\n'
        f'location = "{location}"\n\n'
        "[targets.dev]\n"
        f'database = "{project_id}"\n'
        f'schema = "{dev_dataset_name}"\n'
        'defer_sources_to = "prod"\n\n'
        "[targets.prod]\n"
        f'database = "{project_id}"\n'
        f'schema = "{prod_dataset_name}"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
    )


def prepare_bigquery_waffle_shop(*, tmp_path: Path) -> tuple[Path, str]:
    """Prepare the e2e waffle shop project wired to a unique BigQuery dataset."""

    project_dir: Path = tmp_path / "waffle_shop"
    copytree(WAFFLE_SHOP_DIR, project_dir)
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_e2e")
    project_name: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
    location: str = str(build_bigquery_connection_config(schema=dataset_name)["location"])
    project_contents: str = (
        'name = "waffle_shop"\n'
        'adapter = "bigquery"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        'project = "${ENV:SQB_TEST_BIGQUERY_PROJECT}"\n'
        f'location = "{location}"\n\n'
        "[settings]\n"
        'default_audit_severity = "warn"\n\n'
        "[defaults]\n"
        'materialized = "table"\n\n'
        "[targets.dev]\n"
        f'database = "{project_name}"\n'
        f'schema = "{dataset_name}"\n'
        'defer_sources_to = "dev"\n\n'
        "[targets.prod]\n"
        f'database = "{project_name}"\n'
        f'schema = "{dataset_name}"\n\n'
        "[path_defaults.staging]\n"
        'materialized = "view"\n'
    )
    (project_dir / "sqlbuild_project.toml").write_text(project_contents, encoding="utf-8")
    (project_dir / "sqlbuild_local.toml").write_text(
        build_bigquery_local_config(location=location),
        encoding="utf-8",
    )
    return project_dir, dataset_name


def prepare_bigquery_source_loader_strategies(*, tmp_path: Path) -> tuple[Path, str]:
    """Prepare source-loader strategy fixture wired to a unique BigQuery dataset."""

    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_e2e_load")
    project_dir: Path = prepare_source_loader_strategies(
        tmp_path=tmp_path,
        project_toml=build_bigquery_project_toml(
            project_name="source_loader_strategies",
            dataset_name=dataset_name,
        ),
    )
    return project_dir, dataset_name


def cleanup_bigquery_dataset(*, dataset_name: str) -> None:
    """Drop the generated BigQuery dataset after a test completes."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    project_name: str = str(config["project"])
    connection: Any = adapter.connect(config)
    try:
        connection.client.delete_dataset(
            f"{project_name}.{dataset_name}",
            delete_contents=True,
            not_found_ok=True,
        )
    finally:
        adapter.close(connection)


def ensure_bigquery_dataset_ready(*, dataset_name: str) -> None:
    """Precreate the dataset for commands that write directly into it."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    project_name: str = str(config["project"])
    connection: Any = adapter.connect(config)
    try:
        from google.cloud import bigquery

        dataset: Any = bigquery.Dataset(f"{project_name}.{dataset_name}")
        dataset.location = connection.location
        connection.client.create_dataset(dataset, exists_ok=True)
    finally:
        adapter.close(connection)


def fetch_bigquery_rows(*, dataset_name: str, sql: str) -> tuple[tuple[object, ...], ...]:
    """Fetch rows from BigQuery using the configured test credentials."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    connection: Any = adapter.connect(config)
    try:
        return fetch_rows(adapter=adapter, connection=connection, sql=sql)
    finally:
        adapter.close(connection)


def list_bigquery_scenario_relation_names(*, dataset_name: str) -> tuple[str, ...]:
    """Return scenario artifact relation names in a BigQuery dataset."""

    project_name: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            f"SELECT table_name FROM `{project_name}.{dataset_name}.INFORMATION_SCHEMA.TABLES` "
            "WHERE table_name LIKE '__sqb_%' ORDER BY table_name"
        ),
    )
    return tuple(str(row[0]) for row in rows)


def bigquery_relation_row_count(*, dataset_name: str, relation: str) -> int:
    """Return row count for one BigQuery relation."""

    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=f"SELECT COUNT(*) FROM {relation_name(dataset_name=dataset_name, name=relation)}",
    )
    return int(str(rows[0][0]))


def relation_name(*, dataset_name: str, name: str) -> str:
    """Return a fully qualified relation name for a BigQuery e2e dataset."""

    project_name: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
    return qualified_name(project=project_name, dataset=dataset_name, name=name)


def prepare_bigquery_query_source(*, dataset_name: str) -> str:
    """Create a simple source table used by query CLI tests."""

    table_name: str = relation_name(dataset_name=dataset_name, name="query_source")
    execute_bigquery_sql(
        dataset_name=dataset_name,
        sql=(
            f"CREATE OR REPLACE TABLE {table_name} AS "
            "SELECT 1 AS id, 'alice' AS name UNION ALL SELECT 2 AS id, 'bob' AS name"
        ),
    )
    return table_name


def prepare_bigquery_diff_project(*, tmp_path: Path) -> tuple[Path, str, str]:
    """Prepare a BigQuery-backed diff project with explicit prod/dev target datasets."""

    project_dir: Path = tmp_path / "bigquery_diff_project"
    prod_dataset: str = build_unique_dataset_name(prefix="sqlbuild_diff_prod")
    dev_dataset: str = build_unique_dataset_name(prefix="sqlbuild_diff_dev")
    project_name: str = str(build_bigquery_connection_config(schema=dev_dataset)["project"])
    location: str = str(build_bigquery_connection_config(schema=dev_dataset)["location"])
    project_contents: str = (
        'name = "bigquery_diff_project"\n'
        'adapter = "bigquery"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        'project = "${ENV:SQB_TEST_BIGQUERY_PROJECT}"\n'
        f'location = "{location}"\n\n'
        "[targets.dev]\n"
        f'database = "{project_name}"\n'
        f'schema = "{dev_dataset}"\n\n'
        "[targets.dev.clone]\n"
        "allow_as_clone_origin = true\n"
        "allow_as_clone_destination = true\n\n"
        "[targets.prod]\n"
        f'database = "{project_name}"\n'
        f'schema = "{prod_dataset}"\n\n'
        "[targets.prod.clone]\n"
        "allow_as_clone_origin = true\n"
        "allow_as_clone_destination = false\n\n"
        "[defaults]\n"
        'materialized = "table"\n'
    )
    project_dir.mkdir(parents=True, exist_ok=True)
    (project_dir / "sqlbuild_project.toml").write_text(project_contents, encoding="utf-8")
    (project_dir / "sqlbuild_local.toml").write_text(
        build_bigquery_local_config(location=location),
        encoding="utf-8",
    )
    models_dir: Path = project_dir / "sql" / "models" / "staging"
    models_dir.mkdir(parents=True, exist_ok=True)
    (models_dir / "stg_orders.sql").write_text(
        "MODEL (description 'Test model stg_orders.',\n"
        "  materialized table,\n"
        "  unique_key [order_id],\n"
        "  cursor order_id,\n"
        "  cursor_type integer\n"
        ");\n\n"
        "SELECT * FROM ("
        "SELECT 1 AS order_id, 1 AS customer_id, 100 AS amount_cents UNION ALL "
        "SELECT 2 AS order_id, 2 AS customer_id, 200 AS amount_cents"
        ")",
        encoding="utf-8",
    )
    return project_dir, prod_dataset, dev_dataset


def execute_bigquery_sql(*, dataset_name: str, sql: str) -> None:
    """Execute mutating SQL against a BigQuery dataset."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    connection: Any = adapter.connect(config)
    try:
        ensure_bigquery_dataset_ready(dataset_name=dataset_name)
        adapter.execute(connection=connection, sql=sql)
    finally:
        adapter.close(connection)


def assert_current_bigquery_snapshot_rows(
    *, dataset_name: str, expected_rows: tuple[tuple[object, ...], ...]
) -> None:
    """Assert current snapshot rows for BigQuery real-warehouse e2e tests."""

    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, region_id, plan, CAST(effective_from AS DATE), "
            "CAST(effective_to AS DATE) "
            f"FROM {relation_name(dataset_name=dataset_name, name='current_customer_snapshot')} "
            "ORDER BY customer_id, region_id, effective_from"
        ),
    )
    assert stringify_warehouse_rows(rows) == expected_rows


def assert_bigquery_snapshot_matrix_rows(
    *,
    dataset_name: str,
    expected_current_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    """Assert all compact snapshot matrix rows for BigQuery."""

    assert_current_bigquery_snapshot_rows(
        dataset_name=dataset_name,
        expected_rows=expected_current_rows,
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, plan, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(dataset_name=dataset_name, name='historical_customer_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            "FROM "
            f"{relation_name(dataset_name=dataset_name, name='historical_membership_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
    )
    actual_historical_timestamp_rows: tuple[tuple[object, ...], ...] = stringify_warehouse_rows(
        historical_timestamp_rows
    )
    actual_historical_check_rows: tuple[tuple[object, ...], ...] = stringify_warehouse_rows(
        historical_check_rows
    )
    assert actual_historical_timestamp_rows == expected_historical_timestamp_rows, (
        actual_historical_timestamp_rows
    )
    assert actual_historical_check_rows == expected_historical_check_rows, (
        actual_historical_check_rows
    )


def assert_bigquery_snapshot_apply_rows(
    *,
    dataset_name: str,
    expected_current_check_rows: tuple[tuple[object, ...], ...],
    expected_current_delete_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    """Assert existing-target snapshot apply rows for BigQuery."""

    current_check_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, status, valid_to IS NULL "
            f"FROM {relation_name(dataset_name=dataset_name, name='current_check_snapshot')} "
            "ORDER BY customer_id, status, valid_to IS NULL"
        ),
    )
    current_delete_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, plan, valid_to IS NULL "
            f"FROM {relation_name(dataset_name=dataset_name, name='current_delete_snapshot')} "
            "ORDER BY customer_id, plan, valid_to IS NULL"
        ),
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, plan, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            "FROM "
            f"{relation_name(dataset_name=dataset_name, name='historical_timestamp_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(dataset_name=dataset_name, name='historical_check_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
    )
    assert stringify_warehouse_rows(current_check_rows) == expected_current_check_rows
    assert stringify_warehouse_rows(current_delete_rows) == expected_current_delete_rows
    assert stringify_warehouse_rows(historical_timestamp_rows) == expected_historical_timestamp_rows
    assert stringify_warehouse_rows(historical_check_rows) == expected_historical_check_rows


def write_local_environment_override(*, project_dir: Path, environment: str) -> None:
    """Write a local environment override for BigQuery CLI e2e commands."""

    location: str = str(build_bigquery_connection_config()["location"])
    (project_dir / "sqlbuild_local.toml").write_text(
        build_bigquery_local_config(environment=environment, location=location),
        encoding="utf-8",
    )


def layout_orders_model(partition_by: str, order_id: int = 1) -> str:
    """The orders model, partitioned by `partition_by`, whose source holds only `order_id`."""

    return (
        "MODEL (description 'One row per order.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [order_id],\n"
        f"  bigquery (partition_by '{partition_by}', cluster_by [customer_id],\n"
        "    options (require_partition_filter false)),\n"
        "  snowflake (cluster_by [order_id]),\n"
        ");\n\n"
        f"SELECT {order_id} AS order_id, 7 AS customer_id,\n"
        "  TIMESTAMP '2026-01-05 08:00:00' AS ordered_at,\n"
        "  TIMESTAMP '2026-01-07 08:00:00' AS shipped_at\n"
    )


def layout_table_model(layout: tuple[str, str], order_id: int = 1) -> str:
    """The orders table model, partitioned and clustered by `layout`, holding only `order_id`."""

    partition_by, cluster_by = layout
    return (
        "MODEL (description 'One row per order.',\n"
        f"  bigquery (partition_by '{partition_by}', cluster_by [{cluster_by}]),\n"
        ");\n\n"
        f"SELECT {order_id} AS order_id, 7 AS customer_id, 3 AS product_id,\n"
        "  TIMESTAMP '2026-01-05 08:00:00' AS ordered_at,\n"
        "  TIMESTAMP '2026-01-07 08:00:00' AS shipped_at\n"
    )


def promotion_settings(promotion_mode: str) -> str:
    """The project's table promotion mode, as a `[settings]` table to append."""

    return f'\n[settings]\ntable_promotion_mode = "{promotion_mode}"\n'


def bigquery_table_layout(dataset_name: str) -> tuple[tuple[str, str, object], ...]:
    """The orders table's partitioning and clustering columns from INFORMATION_SCHEMA."""

    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT column_name, is_partitioning_column, clustering_ordinal_position "
            f"FROM {dataset_name}.INFORMATION_SCHEMA.COLUMNS WHERE table_name = 'orders' "
            "AND (is_partitioning_column = 'YES' OR clustering_ordinal_position IS NOT NULL) "
            "ORDER BY column_name"
        ),
    )
    return tuple((str(name), str(partitioning), position) for name, partitioning, position in rows)


def bigquery_order_ids(dataset_name: str) -> tuple[int, ...]:
    """The order ids in the orders table, ascending."""

    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=f"SELECT order_id FROM {dataset_name}.orders ORDER BY 1",
    )
    return tuple(int(str(row[0])) for row in rows)


def build_bigquery_date_snapshot_project_files(
    *,
    project_toml: str,
    dataset_name: str,
    snapshot_config: str = "",
    strategy_lines: str = "  snapshot_strategy timestamp,\n",
) -> dict[str, str]:
    """A snapshot whose `updated_at` is a DATE, read through a view over `raw_plans`."""

    return {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_plans\n"
            "    description: Synthetic customer plans.\n"
            f"    schema: {dataset_name}\n"
            "    table: raw_plans\n"
        ),
        "sql/models/plans_typed.sql": (
            'MODEL (\n  description "Plans by day.",\n  materialized view,\n);\n\n'
            "SELECT customer_id, plan, CAST(updated_at AS DATE) AS updated_on\n"
            'FROM __source("raw_plans")\n'
        ),
        "sql/models/plan_days.sql": (
            "MODEL (\n"
            '  description "Plan history by day.",\n'
            "  materialized snapshot,\n"
            "  unique_key [customer_id],\n"
            f"{strategy_lines}"
            "  updated_at updated_on,\n"
            f"{snapshot_config}"
            ");\n\n"
            'SELECT customer_id, plan, updated_on FROM __ref("plans_typed")\n'
        ),
    }


def declared_keys_customers_model() -> str:
    """Customers with a primary key, which an orders foreign key can reference."""

    return (
        "MODEL (description 'One row per customer.',\n"
        "  columns (customer_id (type INT64, key primary), region (type STRING)),\n"
        ");\n\n"
        "SELECT 7 AS customer_id, 'eu' AS region UNION ALL SELECT 8, 'us'\n"
    )


def declared_keys_customer_regions_model() -> str:
    """A view keyed like customers, which a foreign key can name but no table key can reference."""

    return (
        "MODEL (description 'One row per customer, with its region.',\n"
        "  materialized view,\n"
        "  columns (customer_id (type INT64, key primary), region (type STRING)),\n"
        ");\n\n"
        'SELECT customer_id, region FROM __ref("customers")\n'
    )


def declared_keys_orders_model(*, keys: str, order_ids: tuple[int, ...]) -> str:
    """An incremental orders model merging by order_id, declaring `keys` after its columns."""

    rows: str = " UNION ALL ".join(
        f"SELECT {order_id} AS order_id, 7 AS customer_id, 'eu' AS region" for order_id in order_ids
    )
    return (
        "MODEL (description 'One row per order.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [order_id],\n"
        "  columns (order_id (type INT64), customer_id (type INT64), region (type STRING)),\n"
        f"  keys ({keys}),\n"
        ");\n\n"
        f"{rows}\n"
    )


def bigquery_table_keys(
    *, dataset_name: str, table: str
) -> tuple[tuple[str, ...], tuple[tuple[tuple[str, ...], str, tuple[str, ...]], ...]]:
    """The table's primary key columns and its foreign keys as `(columns, target table, fields)`."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    connection: Any = adapter.connect(config)
    try:
        return read_bigquery_table_keys(
            connection=connection, table_id=f"{config['project']}.{dataset_name}.{table}"
        )
    finally:
        adapter.close(connection)


def bigquery_relation_comments(dataset_name: str) -> dict[str, object]:
    """Each described relation and `relation.column` in `dataset_name`, with its description."""

    project_id: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
    dataset: str = f"`{project_id}.{dataset_name}`"
    rows: tuple[tuple[object, ...], ...] = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT table_name, JSON_VALUE(option_value) FROM"
            f" {dataset}.INFORMATION_SCHEMA.TABLE_OPTIONS WHERE option_name = 'description'"
            " UNION ALL SELECT table_name || '.' || LOWER(column_name), description FROM"
            f" {dataset}.INFORMATION_SCHEMA.COLUMN_FIELD_PATHS WHERE description IS NOT NULL"
        ),
    )
    return {str(row[0]): row[1] for row in rows}


def grant_bigquery_table_role(*, dataset_name: str, name: str, role: str) -> str:
    """Bind `role` on one table to the test's own service account; return that member."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    connection: Any = adapter.connect(config)
    try:
        email: str = str(
            fetch_rows(adapter=adapter, connection=connection, sql="SELECT SESSION_USER()")[0][0]
        )
        kind: str = {True: "serviceAccount", False: "user"}[email.endswith(".gserviceaccount.com")]
        member: str = f"{kind}:{email}"
        table_id: str = f"{config['project']}.{dataset_name}.{name}"
        policy: Any = connection.client.get_iam_policy(table_id)
        policy.bindings.append({"role": role, "members": {member}})
        _ = connection.client.set_iam_policy(table_id, policy)
        return member
    finally:
        adapter.close(connection)


def bigquery_table_role_members(*, dataset_name: str, name: str, role: str) -> frozenset[str]:
    """Members bound to `role` in one table's own IAM policy."""

    adapter: BigQueryAdapter = BigQueryAdapter()
    config: dict[str, object] = build_bigquery_connection_config(schema=dataset_name)
    connection: Any = adapter.connect(config)
    try:
        policy: Any = connection.client.get_iam_policy(f"{config['project']}.{dataset_name}.{name}")
        bound: dict[str, set[str]] = {
            str(binding["role"]): set(map(str, binding["members"])) for binding in policy.bindings
        }
        return frozenset(bound.get(role, set()))
    finally:
        adapter.close(connection)
